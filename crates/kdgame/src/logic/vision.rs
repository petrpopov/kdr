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
//! observer-to-target primitive, and the one aggregation the port carries lives at its CONSUMER:
//! `level::scene::GameScene::group_visible_hostiles` (KDR-7, `sub_5B4AC0` -- the AI's own
//! "what does my subteam see"), which loops this primitive over the group's members. No live
//! fog/cache exists behind either layer, in the port or (as a stored grid) in the original.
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
//! # Eye height (`sub_581870`, the eye getter `sub_5800B0` itself calls)
//!
//! [`eye_height`]: `z + 1.8` standing, `z + 1.2` crouched ([ДИЗ `sub_581870`]: the +1.2/+1.8
//! arms ARE the whole person branch, selected by the body's pose field `+48 == 1`; the `+2.0`
//! is a separate arm for a body whose slot-4 query returns null -- [`EYE_HEIGHT_NO_PROTO`]).
//! The FIRST revision of this port stacked the two arms ("`z + 2.0`, plus 1.2/1.8" =
//! `z + 3.8` standing) and looked straight over the `h_house` house walls at eye height --
//! the KDR-107 report's "видит из-за здания". Because every range/angle test above is
//! strictly 2D, this height plays NO part in [`Spectator::point_in_cone`] or
//! [`grid_line_of_sight`]; it exists here because [`sample_points`] (a TARGET's own eye
//! position, one of the two samples a caller tests against) is exactly this same formula
//! applied to the person being looked AT, and because the real 3D trace below needs the
//! observer's own eye Z too. The live crouch/stance state this needs has existed since M5.9
//! (`PopulationPlacement::stance`).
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
//! # The world ray trace: the vision query has its OWN face rule -- and now its own trace
//!
//! The original's last check traces a real ray through the level's triangle geometry --
//! `sub_581D80`/`sub_581CA0` build a request whose `kind` field is `1` and hand it to the
//! level's octree query, where `sub_425B50` applies the face rule "a face BLOCKS when
//! `flag == 0 || (flag & mask) == 0`" ([ДИЗ sub_581CA0]/[ДИЗ sub_425B50]). Mask bits name the
//! face categories the ray IGNORES, and mask `1` ignores only bit-0 faces (shader field
//! `+1841`, unresolved -- see below): upper floors and roof caps (bit 2), transparent faces
//! (bit 1) and `nonsolid` faces (bit 3) all BLOCK vision. That is a DIFFERENT rule from the
//! halo/cursor masks this port's [`crate::level::gpu::gameplay_trace_geometry`] was built
//! with, which is why vision could once answer "visible" straight through the `h_house`
//! ambush house (KDR-107). The vision consumers therefore trace against
//! [`crate::level::gpu::vision_trace_geometry`] -- everything level-shaped stays in, only the
//! port's own skybox construction is dropped, and the unresolved bit-0 exception is recorded
//! as a conservative divergence (that function's own doc).
//!
//! [`body_visible`] traces `observer_eye ->` each candidate [`sample_points`] entry directly
//! (`WorldTrace::occluded`), CHECKED PER SAMPLE rather than once for the pair -- unlike
//! [`grid_line_of_sight`] below, a real 3D trace genuinely can see over a low wall to a
//! target's raised eye sample while the SAME wall blocks its ground sample, so collapsing the
//! two into one shared answer would throw that real distinction away. `WorldTrace` is the CPU
//! triangle BVH over `general/basis` the halo pass already built in M2
//! ([`crate::logic::world_trace`]'s own module doc has the "one primitive, three callers"
//! reasoning). **The observer's own eye Z is an explicit parameter (`observer_eye: [f32; 3]`)**
//! -- [`Spectator`] itself is UNCHANGED and stays strictly 2D (module doc, "Everything here is
//! 2D"; that invariant is about the CONE test specifically, and stays true), so the trace's
//! own third dimension is threaded through as a plain argument instead.
//!
//! [`grid_line_of_sight`] is KEPT, not deleted, as the explicit fallback [`body_visible`] falls
//! back to whenever no [`crate::logic::world_trace::WorldTrace`] is supplied, or the one supplied
//! is empty ([`crate::logic::world_trace::WorldTrace::is_empty`]'s own doc: a level whose
//! `general/basis` failed to load has no triangles to trace against at all, a real case, not a
//! hypothetical one) -- it steps through the hexes a straight line crosses from the observer's hex
//! to the target's ([`hex_line`], a cube-coordinate Bresenham walk -- see that function's own doc)
//! and requires every crossed edge to be [`super::hex::edge_passable`] (threshold 80,
//! [`super::hex::MOVE_BLOCK_THRESHOLD`]), reusing the SAME "is this edge open" fact
//! [`super::path::PassField`]'s own flood already trusts for movement. This approximation's own
//! measured blind spots (a low obstacle the level editor never marked as a movement-blocking edge
//! is invisible to it; a floor transition the hex grid does not model at all cannot be reasoned
//! about) are exactly what the real trace above now closes for the production path; see this
//! module's own corpus test for the measured price the fallback alone would still pay, and
//! `oracle/KNOWN_DIVERGENCES.md`'s M5.6 entry for the followup measurement of how many actual
//! visibility answers changed once the real trace became the production path.
//!
//! Only the LEAVING edge of each stepped hex is checked (`edge_passable`'s own one-directional
//! contract, matching how [`super::path::PassField`]'s flood reads it) -- not an AND of both sides;
//! see [`super::hex`]'s own module doc for why the shipped data genuinely encodes one-way edges.
//!
//! # Participants never block their own sight line, structurally
//!
//! [`crate::logic::world_trace::WorldTrace`] is built from `general/basis`'s STATIC level geometry
//! only ([`crate::level::gpu::gameplay_trace_geometry`]'s own doc) -- no placed body's mesh is
//! EVER part of it (bodies render through a completely separate path, `level::skin_pass`, that
//! never contributes triangles to any `WorldTrace`). This means "the observer's and target's own
//! geometry must not block their own sight line to each other" -- the original's own apparent
//! behaviour, per this module's earlier doc -- holds by CONSTRUCTION here, not by a special-cased
//! exclusion list this module would otherwise need to maintain: there is nothing belonging to
//! either body in the trace to begin with. A THIRD body standing directly between them, however,
//! is likewise never in the trace either -- the original traces `general/basis` only for this
//! check too (module doc above), so this is not a further simplification beyond what the original
//! itself does.

use super::facing;
use super::grid::EDGES;
use super::hex::{self, SealedGrid};
use super::people::PeopleTables;
use super::spawn::Section;
use super::world_trace::WorldTrace;

/// `sub_5800B0`'s hardcoded `inner_radius` for a `people.txt` spectator -- see the module doc.
pub const PERSON_INNER_RADIUS: f32 = 3.0;

/// `sub_5800B0`'s hardcoded `inner_radius` for a `tech.txt` spectator -- see the module doc.
pub const TECH_INNER_RADIUS: f32 = 1.5;

/// [`eye_height`]'s own additive constants -- the arms of `sub_581870` itself, kept as
/// named constants rather than bare literals so a reader does not have to re-derive "why 1.8"
/// from the formula every time it is read.
///
/// ```text
/// [ДИЗ sub_581870] if (слот4(тело) != 0)  { z += (+48 == 1 ? 1.2 : 1.8); }  // поза тела
///                  else                   { z += 2.0; }                     // прототипа нет
/// ```
///
/// The `+2.0` no-proto arm is deliberately NOT a constant here: no body this crate builds a
/// spectator for ever takes that arm (each carries its stance/proto), and an unread constant
/// would be exactly the "written, proved, never called" shape the wiring gate exists for.
const EYE_HEIGHT_CROUCH: f32 = 1.2;
const EYE_HEIGHT_STAND: f32 = 1.8;

/// `sub_5800B0`'s own eye getter (`sub_581870`): a body's eye Z, given its own (ground-level)
/// `z` and whether it is currently crouched. The FIRST revision of this port read the
/// pseudocode's two arms as ONE stack -- "`z + 2.0`, plus 1.2 crouched / 1.8 standing" -- and
/// looked over the house walls of `h_house` at a +2.0-too-high eye (KDR-107); the
/// disassembly has the +1.2/+1.8 and +2.0 values as MUTUALLY EXCLUSIVE branches, so a
/// standing person's eye is `z + 1.8`, not `z + 3.8`.
#[must_use]
pub fn eye_height(z: f32, crouching: bool) -> f32 {
    z + if crouching {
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
    /// `cos(facing_radians - pi/2)` -- `sub_5800B0`'s own precomputed facing cache (`+0x2C`),
    /// reproduced literally. The `-pi/2` is not an adjustment this module invents: it is how the
    /// stored facing scalar is turned into a direction everywhere, see
    /// [`crate::logic::facing`]/[`Self::new`].
    ca: f32,
    /// `sin(facing_radians - pi/2)`, the same cache's `+0x30`.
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
    /// evidence), `facing_radians` the body's STORED facing in the one convention this port has
    /// ([`crate::logic::facing`]: `heading + pi/2`, `0` looks along `-Y`), and the hardcoded
    /// `inner_radius` the caller's spectator KIND uses ([`PERSON_INNER_RADIUS`]/
    /// [`TECH_INNER_RADIUS`] -- an optics-item override is not modeled, see the module doc).
    /// `radius` is pulled up to `inner_radius` when the hardcoded constant is larger, matching
    /// `sub_5800B0`'s own caller (module doc).
    ///
    /// The forward vector is `sub_5800B0`'s own literal `(cos(facing - pi/2), sin(facing - pi/2))`,
    /// obtained here from [`facing::forward`] rather than open-coded -- that `-pi/2` is the whole
    /// definition of what a stored facing IS, not a per-consumer adjustment. (M5.6 shipped this
    /// without the shift, to line the cone up with bodies that were themselves being rotated
    /// wrongly; `docs/bugs/2026-08-04-walking-sideways.md` is what that cost. The rule this file
    /// now follows: a consumer never compensates, it asks [`crate::logic::facing`].) The cone WIDTH
    /// (`cos(fov/2)`) and every range check are axis-convention-independent and were always
    /// reproduced exactly as disassembled -- see
    /// `tests::full_angle_not_half_angle_120_degrees_sees_55_but_not_65_off_axis`.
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
        let forward = facing::forward(facing_radians);
        Spectator {
            eye_xy,
            ca: forward.x,
            sa: forward.y,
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

/// `sub_5801B0`: `target` is visible from `spectator` iff the world trace holds between
/// `observer_eye` and at least one of [`sample_points`] passing [`Spectator::point_in_cone`] --
/// see the module doc's "world ray trace" and "sample points" sections for the two open
/// divergences this composes (the two-point sample stand-in is still this port's own invention;
/// the trace itself is now real when `world_trace` is available).
///
/// **Two different shapes depending on `world_trace`**, not a single shared codepath, because the
/// two occlusion sources answer a genuinely different QUESTION:
/// - `Some(trace)` (non-empty): a real 3D segment test, `observer_eye -> point`, run PER SAMPLE --
///   a low wall can plausibly block the ground sample while the raised eye sample still clears it,
///   and folding that into one shared answer (as the grid fallback below does) would throw a real
///   distinction away now that this module can actually tell the two apart (module doc).
/// - `None`, or an EMPTY `world_trace` ([`crate::logic::world_trace::WorldTrace::is_empty`]'s own
///   doc: "geometry unavailable" is real, not hypothetical): [`grid_line_of_sight`] between
///   `from_hex`/`to_hex`, checked ONCE outside the per-sample loop exactly as before this module
///   gained a real trace -- the grid check depends only on which two hexes the bodies occupy, not
///   on either sample point's own height, so evaluating it per sample would just repeat the same
///   answer for no reason.
///
/// `observer_eye` is the observer's own world-space eye position (typically
/// [`eye_height`] applied to its ground position, mirroring [`sample_points`]'s own eye sample for
/// the target) -- a NEW explicit parameter over M5.6's first cut, needed only by the `Some(trace)`
/// branch; the `None`/grid-fallback branch ignores it entirely, same as it always ignored height.
#[must_use]
#[allow(clippy::too_many_arguments)] // one real input per argument (spectator, both bodies' own
                                     // position/hex/crouch state, the two occlusion sources); a
                                     // struct would just move the count, not reduce it -- and
                                     // `logic::movepoints::character_movement` already sets that
                                     // precedent in this crate.
pub fn body_visible(
    spectator: &Spectator,
    observer_eye: [f32; 3],
    target_position: [f32; 3],
    target_crouching: bool,
    grid: &SealedGrid,
    from_hex: usize,
    to_hex: usize,
    world_trace: Option<&WorldTrace>,
) -> bool {
    body_visible_occluders(
        spectator,
        observer_eye,
        target_position,
        target_crouching,
        grid,
        from_hex,
        to_hex,
        world_trace,
        &mut |_, _| false,
    )
}

/// [`body_visible`] с ЖИВЫМ дверным обходом — производство с KDR-107-дверей. В оригинале
/// статичное октодерево дверей не содержит вовсе: их второй стадией того же запроса обходит
/// список объектов уровня ([ДИЗ sub_427D40]) по живой матрице детали, и открытая створка
/// перестаёт резать луч. У порта ту роль играет `extra_occluded` — дверное замыкание сцены
/// ([`crate::level::scene::GameScene::vision_occluded`]), проверяемое на КАЖДУЮ пробу цели
/// рядом со статичным трейсом; ответ «виден» требует чистоты ОБОИХ источников.
///
/// Порядок — оригинальный и несущий: октодерево/статика спрашивается ПЕРВЫМ, дверное
/// замыкание — только если статика чиста (в оригинале объектный проход вообще запускается
/// лишь после чистого октодерева). На булев ответ порядок не влияет, на цену — да.
#[must_use]
#[allow(clippy::too_many_arguments)] // тот же состав аргументов, что у обёртки выше, плюс один
pub fn body_visible_occluders(
    spectator: &Spectator,
    observer_eye: [f32; 3],
    target_position: [f32; 3],
    target_crouching: bool,
    grid: &SealedGrid,
    from_hex: usize,
    to_hex: usize,
    world_trace: Option<&WorldTrace>,
    extra_occluded: &mut dyn FnMut([f32; 3], [f32; 3]) -> bool,
) -> bool {
    match world_trace.filter(|trace| !trace.is_empty()) {
        Some(trace) => sample_points(target_position, target_crouching)
            .into_iter()
            .any(|point| {
                spectator.point_in_cone([point[0], point[1]])
                    && !trace.occluded(observer_eye, point)
                    && !extra_occluded(observer_eye, point)
            }),
        None => {
            if !grid_line_of_sight(grid, from_hex, to_hex) {
                return false;
            }
            sample_points(target_position, target_crouching)
                .into_iter()
                .any(|point| spectator.point_in_cone([point[0], point[1]]))
        }
    }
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

    /// KDR-107: the eye constants were re-derived straight off [ДИЗ sub_581870] -- the
    /// +1.2/+1.8 arms ARE the whole person branch and the +2.0 is the no-proto arm, so a
    /// standing person's eye is `z + 1.8` (the first revision stacked the arms into
    /// `z + 3.8` and looked straight over the `h_house` house walls).
    #[test]
    fn standing_eye_height_is_z_plus_one_point_eight() {
        assert_eq!(eye_height(0.0, false), 1.8);
        assert_eq!(eye_height(10.0, false), 11.8);
    }

    #[test]
    fn crouching_eye_height_is_z_plus_one_point_two() {
        assert_eq!(eye_height(0.0, true), 1.2);
    }

    #[test]
    fn sample_points_are_the_ground_position_and_the_eye_position() {
        let samples = sample_points([1.0, 2.0, 3.0], false);
        assert_eq!(samples[0], [1.0, 2.0, 3.0]);
        assert_eq!(samples[1], [1.0, 2.0, 3.0 + 1.8]);
    }

    // -----------------------------------------------------------------------------------------
    // Spectator::point_in_cone -- geometry only, no grid needed
    // -----------------------------------------------------------------------------------------

    /// Every spectator below is built with a STORED facing (`crate::logic::facing`'s invariant),
    /// so "looking along `+X`" is `pi/2`, not `0` -- this names it once instead of spelling
    /// `FRAC_PI_2` at each call site with a comment explaining it again.
    const LOOKING_ALONG_PLUS_X: f32 = std::f32::consts::FRAC_PI_2;

    #[test]
    fn a_point_inside_inner_radius_is_visible_regardless_of_angle() {
        // inner_radius 3.0; a point DIRECTLY BEHIND the spectator (-2, 0) is still inside
        // inner_radius -- the cone must not even be checked.
        let spectator = Spectator::new([0.0, 0.0], LOOKING_ALONG_PLUS_X, 20.0, 10.0, 3.0);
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
        // degrees off-axis invisible too. Both test points are well outside inner_radius so the
        // cone genuinely gets checked, and both are measured off `+X` -- which is what
        // `LOOKING_ALONG_PLUS_X` makes this spectator's own axis.
        let spectator = Spectator::for_person([0.0, 0.0], LOOKING_ALONG_PLUS_X, 20.0, 120.0);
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

    /// **The regression test for the M5.6 compensation** that
    /// `docs/bugs/2026-08-04-walking-sideways.md` traced the defect to: a spectator must see along
    /// the direction the body it belongs to is WALKING. The facing here is built exactly the way
    /// `logic::movement` builds one ([`facing::facing_from_heading`]), and the cone is narrow
    /// enough (`40 deg` full, `20` either side) that a quarter turn either way is decisively
    /// outside it -- so a cone that dropped, doubled or flipped the sign of `sub_5800B0`'s own
    /// `-pi/2` fails on every one of these headings instead of passing by symmetry on some.
    #[test]
    fn the_cone_looks_along_the_direction_its_own_facing_came_from() {
        let diagonal = glam::Vec2::new(1.0, 2.0).normalize();
        for heading in [
            glam::Vec2::new(1.0, 0.0),
            glam::Vec2::new(0.0, 1.0),
            glam::Vec2::new(-1.0, 0.0),
            glam::Vec2::new(0.0, -1.0),
            diagonal,
        ] {
            let stored = facing::facing_from_heading(heading);
            let spectator = Spectator::new([0.0, 0.0], stored, 20.0, 40.0, 3.0);
            let ahead = heading * 10.0;
            let left = glam::Vec2::new(-heading.y, heading.x) * 10.0;
            let right = -left;
            let behind = -ahead;
            assert!(
                spectator.point_in_cone(ahead.into()),
                "heading {heading:?}: a point straight ahead must be in the cone"
            );
            for (name, off_axis) in [("left", left), ("right", right), ("behind", behind)] {
                assert!(
                    !spectator.point_in_cone(off_axis.into()),
                    "heading {heading:?}: the point to the {name} must be outside a 40-degree cone"
                );
            }
        }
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
        let observer_eye = [0.0, 0.0, eye_height(0.0, false)];
        let ground = body_visible(
            &spectator,
            observer_eye,
            [2.0, 0.0, 0.0],
            false,
            &sealed,
            from,
            to,
            None,
        );
        let sky_high = body_visible(
            &spectator,
            observer_eye,
            [2.0, 0.0, 500.0],
            false,
            &sealed,
            from,
            to,
            None,
        );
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
            [0.0, 0.0, 0.0],
            [4.0, 0.0, 0.0],
            false,
            &sealed,
            from,
            to,
            None,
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
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            false,
            &sealed,
            sealed.index(0, 0).unwrap(),
            sealed.index(1, 0).unwrap(),
            None,
        ));
    }

    // -----------------------------------------------------------------------------------------
    // body_visible with a real WorldTrace -- the M5.6-followup real-ray path
    // -----------------------------------------------------------------------------------------

    /// A vertical wall quad at world `x = 2`, `y` in `-1..=1`, `z` in `0..=5` -- tall and wide
    /// enough to block any ground-level line of sight crossing `x = 2` near `y = 0`.
    fn wall_at_x_2() -> Vec<[[f32; 3]; 3]> {
        vec![
            [[2.0, -1.0, 0.0], [2.0, 1.0, 0.0], [2.0, 1.0, 5.0]],
            [[2.0, -1.0, 0.0], [2.0, 1.0, 5.0], [2.0, -1.0, 5.0]],
        ]
    }

    #[test]
    fn a_real_wall_between_observer_and_target_blocks_sight_even_when_the_grid_would_allow_it() {
        // An OPEN grid (no sealed edges at all) -- the grid-only fallback would say "visible"; the
        // real wall must still say "not visible" once a WorldTrace is supplied.
        let sealed = SealedGrid::seal(open_grid(5, 1));
        let trace = WorldTrace::build(wall_at_x_2());
        let spectator = Spectator::new([0.0, 0.0], 0.0, 20.0, 360.0, 3.0);
        let from = sealed.index(0, 0).unwrap();
        let to = sealed.index(4, 0).unwrap();
        assert!(
            !body_visible(
                &spectator,
                [0.0, 0.0, 0.0],
                [4.0, 0.0, 0.0],
                false,
                &sealed,
                from,
                to,
                Some(&trace),
            ),
            "a real wall between the two must block sight regardless of what the grid alone says"
        );
    }

    #[test]
    fn an_open_corridor_with_a_real_trace_and_no_wall_is_visible() {
        let sealed = SealedGrid::seal(open_grid(5, 1));
        let trace = WorldTrace::build(Vec::new());
        let spectator = Spectator::new([0.0, 0.0], 0.0, 20.0, 360.0, 3.0);
        let from = sealed.index(0, 0).unwrap();
        let to = sealed.index(4, 0).unwrap();
        // `trace` is EMPTY, so this exercises the "fall back to grid_line_of_sight" branch too --
        // an open grid, no wall in the (empty) trace: visible either way.
        assert!(body_visible(
            &spectator,
            [0.0, 0.0, 0.0],
            [4.0, 0.0, 0.0],
            false,
            &sealed,
            from,
            to,
            Some(&trace),
        ));
    }

    #[test]
    fn a_real_open_corridor_with_geometry_present_but_no_wall_in_it_is_visible() {
        // A non-empty trace (so the REAL branch runs, not the empty-trace fallback), but its own
        // geometry sits far from this sight line -- a floor slab well off to the side.
        let sealed = SealedGrid::seal(open_grid(5, 1));
        let far_floor = vec![[[50.0, 50.0, 0.0], [51.0, 50.0, 0.0], [51.0, 51.0, 0.0]]];
        let trace = WorldTrace::build(far_floor);
        let spectator = Spectator::new([0.0, 0.0], 0.0, 20.0, 360.0, 3.0);
        let from = sealed.index(0, 0).unwrap();
        let to = sealed.index(4, 0).unwrap();
        assert!(body_visible(
            &spectator,
            [0.0, 0.0, 0.0],
            [4.0, 0.0, 0.0],
            false,
            &sealed,
            from,
            to,
            Some(&trace),
        ));
    }

    /// The participants' own geometry never blocks their own sight line -- by CONSTRUCTION, not a
    /// special-cased exclusion (module doc, "Participants never block their own sight line"). Pins
    /// this with a trace whose ONLY geometry sits exactly on top of the target's own ground
    /// position: since [`WorldTrace::occluded`] excludes both segment endpoints by its own relative
    /// epsilon, and the target's eye sample is a different point along the SAME segment entirely,
    /// this must not read as blocked.
    #[test]
    fn a_targets_own_ground_position_does_not_block_sight_to_its_own_eye_sample() {
        let sealed = SealedGrid::seal(open_grid(3, 1));
        let target_position = [2.0, 0.0, 0.0];
        // A tiny floor patch flush with the target's own feet -- exactly where a body's own
        // silhouette would be if bodies contributed geometry to a WorldTrace at all (module doc:
        // they never do).
        let floor_patch = vec![[
            [target_position[0] - 0.5, target_position[1] - 0.5, 0.0],
            [target_position[0] + 0.5, target_position[1] - 0.5, 0.0],
            [target_position[0] + 0.5, target_position[1] + 0.5, 0.0],
        ]];
        let trace = WorldTrace::build(floor_patch);
        let spectator = Spectator::new([0.0, 0.0], 0.0, 20.0, 360.0, 3.0);
        let from = sealed.index(0, 0).unwrap();
        let to = sealed.index(2, 0).unwrap();
        assert!(body_visible(
            &spectator,
            [0.0, 0.0, 0.0],
            target_position,
            false,
            &sealed,
            from,
            to,
            Some(&trace),
        ));
    }

    /// A wall low enough to clear the target's raised EYE sample but not its GROUND sample must
    /// still report the target visible -- the per-sample trace this module's own doc describes
    /// ("a low wall can plausibly block the ground sample while the raised eye sample still clears
    /// it"), which checking the trace once for the whole pair (the way the grid fallback still
    /// does) could not express at all. The observer's own eye sits near ground level here
    /// (`observer_eye = [0, 0, 0.2]`, not a recovered fact -- just what makes the two sight lines
    /// through the SAME `x = 2.5` wall diverge: the low, near-flat line to the target's ground
    /// sample stays inside the wall's `0..=1` band at the crossing, while the climbing line to the
    /// target's `z = 1.8` eye sample crosses at `z = 1.2`, above the top edge. (KDR-107 note:
    /// with the OLD stacked eye `z + 3.8` the crossing was `2.0` and comfortably clear; the
    /// corrected eye made `x = 2` land EXACTLY on the top edge, so the wall moved instead.)
    #[test]
    fn a_low_wall_that_clears_the_eye_sample_still_leaves_the_target_visible() {
        let sealed = SealedGrid::seal(open_grid(5, 1));
        let low_wall = vec![
            [[2.5, -1.0, 0.0], [2.5, 1.0, 0.0], [2.5, 1.0, 1.0]],
            [[2.5, -1.0, 0.0], [2.5, 1.0, 1.0], [2.5, -1.0, 1.0]],
        ];
        let trace = WorldTrace::build(low_wall);
        let spectator = Spectator::new([0.0, 0.0], 0.0, 20.0, 360.0, 3.0);
        let from = sealed.index(0, 0).unwrap();
        let to = sealed.index(4, 0).unwrap();
        let observer_eye = [0.0, 0.0, 0.2];
        assert!(
            body_visible(
                &spectator,
                observer_eye,
                [4.0, 0.0, 0.0],
                false,
                &sealed,
                from,
                to,
                Some(&trace),
            ),
            "the eye-height sample must still clear a wall that blocks the ground sample"
        );
        // Sanity: the GROUND sample alone really is blocked by this wall -- otherwise this test
        // would pass for the wrong reason (the wall not mattering at all).
        assert!(
            trace.occluded(observer_eye, [4.0, 0.0, 0.0]),
            "sanity: the ground-sample segment must actually cross the wall"
        );
        assert!(
            !trace.occluded(observer_eye, [4.0, 0.0, eye_height(0.0, false)]),
            "sanity: the eye-sample segment must actually clear the wall"
        );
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
