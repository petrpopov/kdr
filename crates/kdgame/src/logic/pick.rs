//! M5.4 screen-to-world picking: what the tactical cursor's single ray actually hits.
//!
//! `kdgame.exe:sub_570DA0` rebuilds a `CursorDeviceImp` every frame and, when the cursor is not
//! over the GUI, unprojects the mouse into a world-space ray (`sub_494840`,
//! [`super::super::level::camera::Camera::cursor_ray`]) and traces it with the SAME `ShotTracer`
//! class the line-of-fire uses (`sub_4993C0`/`sub_5208F0`), only with a different trace mask
//! (`103 = 0x67`). Recon settled FIVE possible outcomes of that one trace (M5.4 task brief's own
//! table); this module reproduces the two that matter for a tactical cursor -- hitting a BODY
//! (kind 3, no hex computed at all) and hitting STATIC LEVEL GEOMETRY (kind 2, hex read off the
//! hit point's `(x, y)`, `z` ignored, [`crate::logic::hex::world_to_hex_coords`]'s own domain
//! note) -- plus the "hit nothing" fallback (kind 1, `point = origin + dir * `[`MISS_DISTANCE`]).
//! ⭐ Волна 4: kind 4 (NAMED OBJECT) больше не «out of scope» — [`Pick::Named`] ловит луч
//! против [`ObjectCandidate`] (AABB размещения, тот же, что у пули с KDR-145), а point
//! sprites (kind 5, masked off for the cursor per the task brief) остаются вне области.
//!
//! # One simplification remains open, one is now closed (`oracle/KNOWN_DIVERGENCES.md`'s M5.4
//! # entry)
//!
//! * **Bodies are still picked as vertical cylinders, not their posed mesh/OBB.** A faithful port
//!   would trace against each body's `Vis::MeshState` the way `vis_mesh`'s own `traceRay` already
//!   does for line-of-fire -- but that needs a POSED skeleton per candidate body, rebuilt from
//!   whichever clip it is currently playing, which this module does not have (and re-posing every
//!   placed body on every mouse-move tick would not be free either). [`BODY_PICK_RADIUS`]/
//!   [`BODY_PICK_HEIGHT`] are a fixed stand-in cylinder, sized off the overlapping-characters bug
//!   investigation's OWN corpus measurement (`docs/bugs/2026-08-01-overlapping-characters.md`:
//!   the worst measured silhouette radius across every idle clip is `0.435`; [`BODY_PICK_RADIUS`]
//!   rounds that up to `0.5` rather than trying to read a real bounding radius nothing in this
//!   crate currently exposes per-body). Unchanged by this module's own real-geometry trace below --
//!   still open.
//! * **Level geometry picking now has TWO paths.** [`pick_ray_world`] traces
//!   [`crate::logic::world_trace::WorldTrace`] -- the same CPU triangle BVH over `general/basis`
//!   the halo pass already built in M2, now shared from `logic` (that type's own module doc has
//!   the full "why one primitive, three callers" reasoning) -- and resolves the hit point's `(x,
//!   y)` to a real hex, `z` ignored, matching `sub_570DA0`'s own kind-2 outcome. [`pick_ray`]
//!   itself is UNCHANGED (still [`ground_hit`]'s height-field march) and stays exported for the
//!   handful of pre-existing callers that only ever had a [`crate::logic::grid::Grid`] to trace
//!   against -- [`geometry_hit`]/[`pick_ray_world`] fall back to the SAME height-field march
//!   whenever no [`crate::logic::world_trace::WorldTrace`] is supplied, or the one supplied is
//!   empty (`WorldTrace::is_empty`'s own doc: "geometry unavailable" is a real, not hypothetical,
//!   case -- a level whose `general/basis` failed to load has no triangles to trace at all). The
//!   production caller (`crate::level::scene::GameScene::update_cursor_pick`) always calls
//!   [`pick_ray_world`] now.
//!
//!   **Measured, M5.4-followup review** (`tests/logic_pick.rs`, a `4800`-ray sweep per level over
//!   the shipped corpus, same methodology the original M5.4 review used to find the height-field's
//!   own cost): of the rays that hit a real hex under the old height-field march, the fraction
//!   whose reported hex changed once resolved against the real triangle trace instead was
//!   measured directly -- see `oracle/KNOWN_DIVERGENCES.md`'s M5.4 entry for the exact numbers on
//!   each sampled map. The height-field approximation is exactly the coarse height-only march its
//!   own name says: it does not know about a wall at all, only about which hex's floor a straight
//!   vertical column crosses first, so it is the real trace that now decides which hex a click on
//!   an occluded interior actually lands on.
//!
//! # Priority is nearest-hit, not "body always wins"
//!
//! The task brief phrases the M5.4 spec as "body outranks hex" ("тело приоритетнее гекса"), but
//! the ORIGINAL only has ONE ray with mutually exclusive outcomes -- whichever surface the trace
//! actually reaches first. [`pick_ray`] reproduces that directly: it compares the two candidate
//! distances and returns whichever is nearer, which happens to give "body wins" in EVERY case a
//! body sits between the camera and the floor beneath it (a cylinder never has a positive-distance
//! floor hit closer than its own surface, from any external viewpoint), without hard-coding an
//! unconditional preference that would misbehave the moment a body is BEHIND the hex under the
//! cursor (looking past a body at a nearer, unrelated floor tile). See this module's own
//! `a_body_far_off_axis_does_not_shadow_a_genuinely_nearer_hex` test for the specific case that
//! would break if this became "prefer body whenever one exists".
//!
//! [`world_to_hex_coords`]: super::hex::world_to_hex_coords

use super::grid::Grid;
use super::world_trace::WorldTrace;
use glam::Vec3;

/// `sub_570DA0`'s kind-1 literal: when the trace hits nothing at all, the reported world point is
/// `origin + dir * 50`, not a null/sentinel value -- a faithful disassembled fact, reproduced
/// verbatim in [`pick_ray`]'s `Pick::Miss` arm.
///
/// **This is NOT the trace's search cutoff** -- an earlier revision of this module conflated the
/// two (reusing this same `50.0` as the maximum distance [`ground_hit`]/a body candidate would
/// even be considered at), which left picking dead on this port's own DEFAULT level camera:
/// [`crate::level::camera::Camera::from_bounds`] frames a level from `2.2 * bounds_radius` away,
/// and `h_house`'s own grid alone (77 rows, `76 * HEX_STEP_Y ~= 66` world units) already puts that
/// well past `50`. The search cutoff is now [`pick_ray`]'s own `max_distance` PARAMETER, supplied
/// by the caller (`crate::level::scene::GameScene::update_cursor_pick` passes
/// `Camera::far_plane()`) -- see `oracle/KNOWN_DIVERGENCES.md`'s M5.4 entry for the divergence
/// this now is (the original's own tactical camera sits close enough to the ground that its own
/// trace mask's implicit range and this literal never disagreed the way a `from_bounds`-framed
/// free camera does).
pub const MISS_DISTANCE: f32 = 50.0;

/// [`ground_hit`]'s ray-march step, in world units -- see the module doc's height-field
/// simplification. A tenth of a hex's own `1.0`-unit pitch keeps the march from stepping clean
/// over a real floor transition on every shipped grid's spacing while staying cheap enough to run
/// once per render call even at a `max_distance` several times [`MISS_DISTANCE`] (a level's own
/// `far_plane`, in practice -- see [`MISS_DISTANCE`]'s own doc).
pub const GROUND_TRACE_STEP: f32 = 0.1;

/// A placed body's pick cylinder radius, in world units -- see the module doc's body-picking
/// simplification for the corpus measurement this rounds up from (`0.435`, the overlapping-
/// characters bug investigation's own worst-case idle-clip silhouette radius).
pub const BODY_PICK_RADIUS: f32 = 0.5;

/// A placed body's pick cylinder height, in world units, measured up from
/// [`BodyCandidate::base`] (a body's own `Grid::hexes[hex].center`, i.e. FEET level, matching
/// [`crate::level::gpu::PlacedCharacterInstance::position`]'s own doc). Not a measured fact --
/// there is no recovered "character height" anywhere in this crate's corpus -- just a generous
/// human-scale upper bound so a click anywhere on a standing body's visible silhouette hits the
/// cylinder rather than sailing over its head.
///
/// **M5.9: a CROUCHED body keeps this same cylinder, and that is not the mistake it looks like.**
/// Recon's exhaustive sweep of all seven readers of the original's own stance flag
/// (`*(sub_5164E0(x) + 48) == 1`, recon note `0x527930`) found that the hit/pick volume is not one
/// of them: the original never consults a body's posture when sizing what a ray can hit, so this
/// port's fixed cylinder does not become WRONGER for a crouched body than it already is for a
/// standing one in the one way that would have mattered. What is still open is unchanged and has
/// nothing to do with stance: the original traces the POSED MESH (`vis_mesh::traceRay` against a
/// live `Vis::MeshState`), so a crouched body's real silhouette is shorter than `1.9` there and
/// this cylinder over-covers it -- exactly as it already over-covers a standing body mid-clip.
pub const BODY_PICK_HEIGHT: f32 = 1.9;

/// One candidate NAMED OBJECT (`kind 4` of `sub_570DA0`'s outcome table) the cursor ray can hit --
/// ⭐ волна 4, the first kind-4 producer this port has had. The original traces the ray against
/// each placed object's MESH and reports the nearest; this port traces the same axis-aligned
/// [`crate::logic::objects::LevelObject::box_aabb`] the bullet path already uses (KDR-145's own
/// approximation of the posed mesh), so a terminal front face, an ATM wall recess or a hanging
/// console catch the cursor by ANY of their pixels instead of only the one placement hex.
///
/// Deliberately an id and two corners, not a borrow of the richer type -- same discipline as
/// [`BodyCandidate`], so this module stays free of a `level::scene` dependency.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ObjectCandidate {
    /// Caller-chosen identity -- in practice the placement's index into
    /// `LevelObjects`/`LevelDocument::object_placements`, which the caller maps back to a name.
    pub id: u32,
    /// The AABB's low corner (`LevelObject::box_aabb()`'s first half).
    pub low: [f32; 3],
    /// The AABB's high corner.
    pub high: [f32; 3],
}

/// One candidate body [`pick_ray`] can hit -- deliberately just an id and a base position, not a
/// borrow of whatever richer type the caller's own placement list uses
/// ([`crate::level::scene::PopulationPlacement`], in practice), so this module stays free of a
/// dependency on `level::scene` (the reverse dependency already exists: `level::scene` will import
/// FROM `logic::pick`, not the other way around).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BodyCandidate {
    /// Caller-chosen identity -- in practice an index into the caller's own placement list, per
    /// [`crate::level::scene::GameScene`]'s own doc on how it resolves this back to a body.
    pub id: u32,
    /// World-space FEET position -- see [`BODY_PICK_HEIGHT`]'s own doc for why the cylinder
    /// extends only upward from this.
    pub base: [f32; 3],
}

/// What one cursor ray hit -- the reduced, port-relevant shape of `sub_570DA0`'s five-outcome
/// table (module doc). `distance` is always the ray parameter `t` the hit point sits at
/// (`origin + direction * distance`), so a caller wanting the point back can always recompute it
/// without this module needing to also carry `point` on every variant that already implies one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pick {
    /// Kind 3: a body's pick cylinder was hit nearest. No hex is reported here, matching the
    /// original ("гекс НЕ вычисляется") -- a caller that still wants "the hex under the cursor"
    /// while hovering a body must ask [`ground_hit`] separately if it needs that, same as the
    /// original simply does not offer it on this path either.
    Body {
        id: u32,
        point: [f32; 3],
        distance: f32,
    },
    /// Kind 2: static level geometry was hit nearest, and its `(x, y)` resolved to a real hex on
    /// `grid` -- a real triangle trace under [`pick_ray_world`] ([`geometry_hit`]), or the
    /// height-field march under plain [`pick_ray`] (see the module doc's "Level geometry picking
    /// now has TWO paths" section).
    Hex {
        hex: usize,
        point: [f32; 3],
        distance: f32,
    },
    /// Kind 1: nothing within [`MISS_DISTANCE`] -- `point` is `origin + direction * MISS_DISTANCE`
    /// verbatim, the original's own fallback.
    Miss { point: [f32; 3] },
    /// ⭐ Волна 4, kind 4: a NAMED OBJECT's pick AABB was hit nearest -- the outcome the module
    /// doc used to call "out of scope". `id` is the caller's own
    /// [`ObjectCandidate::id`] (a placement index, in practice); like kind 3, no hex is
    /// reported -- the caller that wants "the hex under the object" asks for it separately
    /// (the original resolves the ENTITY by name, the port resolves the placement by index).
    Named {
        id: u32,
        point: [f32; 3],
        distance: f32,
    },
}

impl Pick {
    /// The world point this pick reports, whichever variant it is -- `sub_570DA0`'s `+116..124`
    /// slot, populated on every outcome including the miss fallback.
    #[must_use]
    pub fn point(&self) -> [f32; 3] {
        match self {
            Pick::Body { point, .. }
            | Pick::Named { point, .. }
            | Pick::Hex { point, .. }
            | Pick::Miss { point } => *point,
        }
    }

    /// The hex this pick resolved, if any -- `Some` only for [`Pick::Hex`], matching the
    /// original's own "hex and entity are mutually exclusive outcomes" rule (module doc).
    #[must_use]
    pub fn hex(&self) -> Option<usize> {
        match self {
            Pick::Hex { hex, .. } => Some(*hex),
            _ => None,
        }
    }

    /// The body id this pick resolved, if any -- `Some` only for [`Pick::Body`].
    #[must_use]
    pub fn body(&self) -> Option<u32> {
        match self {
            Pick::Body { id, .. } => Some(*id),
            _ => None,
        }
    }

    /// ⭐ Волна 4: the named-object id this pick resolved, if any -- `Some` only for
    /// [`Pick::Named`].
    #[must_use]
    pub fn named(&self) -> Option<u32> {
        match self {
            Pick::Named { id, .. } => Some(*id),
            _ => None,
        }
    }
}

/// Traces `origin + direction * t` (`direction` need not be normalized, but every caller in this
/// crate hands [`crate::level::camera::Camera::cursor_ray`]'s already-normalized output) against
/// `bodies` and `grid`'s own height field, returning whichever surface is hit NEAREST -- see the
/// module doc for why this is nearest-hit rather than an unconditional body preference.
///
/// **This is the pre-`WorldTrace` entry point, unchanged since M5.4** -- kept exported, not
/// deprecated, because it needs nothing but a [`Grid`] to trace against, which makes it the
/// right tool for a synthetic test or a caller with no [`crate::logic::world_trace::WorldTrace`]
/// on hand at all. [`pick_ray_world`] is the same trace with a real triangle mesh available too;
/// every PRODUCTION caller (`crate::level::scene::GameScene::update_cursor_pick`) uses that one.
/// The two share [`pick_ray_impl`], so neither can drift from the other's body-cylinder or
/// miss-fallback handling.
///
/// `max_distance` is the trace's own search cutoff -- deliberately a PARAMETER, not
/// [`MISS_DISTANCE`] (see that constant's own doc for why conflating the two left picking dead at
/// this port's default camera distance). The `Pick::Miss` fallback point is always
/// `origin + direction * `[`MISS_DISTANCE`] regardless of what `max_distance` the caller passed --
/// that literal is a disassembled fact about what the ORIGINAL reports on a miss, independent of
/// how far this port's own trace searched to conclude there was nothing to hit.
#[must_use]
pub fn pick_ray(
    origin: Vec3,
    direction: Vec3,
    grid: &Grid,
    bodies: &[BodyCandidate],
    max_distance: f32,
) -> Pick {
    pick_ray_impl(origin, direction, grid, None, bodies, &[], max_distance)
}

/// [`pick_ray`], but level geometry is resolved against a real triangle trace
/// ([`crate::logic::world_trace::WorldTrace::cast`]) when `world_trace` is `Some` and non-empty --
/// `sub_570DA0`'s own kind-2 outcome, faithfully: the hit point's `(x, y)` decides the hex, `z`
/// ignored, same as [`super::hex::world_to_hex_coords`]'s own domain note already required of the
/// height-field march this replaces. Falls back to [`ground_hit`] (the SAME height-field march
/// [`pick_ray`] always used) whenever `world_trace` is `None` OR
/// [`crate::logic::world_trace::WorldTrace::is_empty`] -- a level whose `general/basis` failed to
/// load, or a caller (a test, in practice) that never built one, is a real "geometry unavailable"
/// case this module must not panic or silently return `Pick::Miss` for when the coarser
/// approximation could still answer.
///
/// ⭐ Волна 4: `objects` -- the kind-4 candidates ([`ObjectCandidate`]); each is traced by its
/// axis-aligned box and the NEAREST of {body, object, ground} wins (module doc, "Priority is
/// nearest-hit"). Pass `&[]` to reproduce the pre-wave behaviour exactly.
///
/// **Measured cost of the fallback this replaces**: `oracle/KNOWN_DIVERGENCES.md`'s M5.4 entry
/// records `30.4%`/`50.2%`/`66.0%` of the OLD height-field's own hex reports sitting behind a wall
/// column the real trace would have stopped at first, across three shipped interior levels -- see
/// this module's own doc, "Level geometry picking now has TWO paths" section, for the followup
/// measurement of how many actual hex answers changed once [`pick_ray_world`] became the
/// production path.
#[must_use]
pub fn pick_ray_world(
    origin: Vec3,
    direction: Vec3,
    grid: &Grid,
    world_trace: Option<&WorldTrace>,
    bodies: &[BodyCandidate],
    objects: &[ObjectCandidate],
    max_distance: f32,
) -> Pick {
    pick_ray_impl(
        origin,
        direction,
        grid,
        world_trace,
        bodies,
        objects,
        max_distance,
    )
}

/// The body shared by [`pick_ray`]/[`pick_ray_world`] -- see [`pick_ray`]'s own doc for why this
/// module keeps both public entry points rather than folding one into the other.
fn pick_ray_impl(
    origin: Vec3,
    direction: Vec3,
    grid: &Grid,
    world_trace: Option<&WorldTrace>,
    bodies: &[BodyCandidate],
    objects: &[ObjectCandidate],
    max_distance: f32,
) -> Pick {
    let body_hit = bodies
        .iter()
        .filter_map(|body| {
            ray_vs_vertical_cylinder(
                origin,
                direction,
                Vec3::from_array(body.base),
                BODY_PICK_RADIUS,
                BODY_PICK_HEIGHT,
            )
            .filter(|&distance| (0.0..=max_distance).contains(&distance))
            .map(|distance| (body.id, distance))
        })
        .min_by(|(_, a), (_, b)| a.total_cmp(b));

    // ⭐ Волна 4: kind 4 -- nearest named-object AABB hit inside the search cutoff. Same
    // nearest-hit discipline as the body above: an object whose box is genuinely farther than the
    // ground it stands against must not shadow that ground.
    let object_hit = objects
        .iter()
        .filter_map(|object| {
            ray_vs_aabb(origin, direction, object.low, object.high)
                .filter(|&distance| (0.0..=max_distance).contains(&distance))
                .map(|distance| (object.id, distance))
        })
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
        .filter(|&(id, _)| {
            // AABB шире меша: прилавок/стойка «накрывают» стоящего за/в них торговца, и
            // надутая коробка перебивала бы клик по телу. Человек, чьё основание лежит
            // внутри коробки объекта, специфичнее мебели — объект уступает ему.
            let Some((body_id, _)) = body_hit else {
                return true;
            };
            let Some(body) = bodies.iter().find(|candidate| candidate.id == body_id) else {
                return true;
            };
            let Some(object) = objects.iter().find(|candidate| candidate.id == id) else {
                return true;
            };
            !(object.low[0]..=object.high[0]).contains(&body.base[0])
                || !(object.low[1]..=object.high[1]).contains(&body.base[1])
                || !(object.low[2]..=object.high[2]).contains(&body.base[2])
        });

    let ground = match world_trace.filter(|trace| !trace.is_empty()) {
        Some(trace) => geometry_hit(origin, direction, trace, grid, max_distance),
        None => ground_hit(origin, direction, grid, GROUND_TRACE_STEP, max_distance),
    };

    // Nearest of the three candidates; ties resolve body < object < ground, which keeps "kind 4
    // above ground" and the body's old `<=`-over-ground behaviour in one place.
    let candidates = body_hit
        .map(|(id, distance)| (0u8, id, distance))
        .into_iter()
        .chain(object_hit.map(|(id, distance)| (1u8, id, distance)))
        .chain(ground.map(|(distance, hex)| (2u8, hex as u32, distance)));
    let Some((kind, id, distance)) =
        candidates.min_by(|(kind_a, _, distance_a), (kind_b, _, distance_b)| {
            distance_a
                .total_cmp(distance_b)
                .then_with(|| kind_a.cmp(kind_b))
        })
    else {
        return Pick::Miss {
            point: (origin + direction * MISS_DISTANCE).to_array(),
        };
    };
    let point = (origin + direction * distance).to_array();
    match kind {
        0 => Pick::Body {
            id,
            point,
            distance,
        },
        1 => Pick::Named {
            id,
            point,
            distance,
        },
        _ => Pick::Hex {
            hex: id as usize,
            point,
            distance,
        },
    }
}

/// Nearest positive intersection distance of `origin + direction * t` with the axis-aligned box
/// `low..high` -- the classic slab test, all three axis pairs; a ray whose origin already sits
/// inside the box answers `t = 0` (the origin is the inside).
/// `direction` need not be normalized; the returned `t` is in `direction`'s own units.
#[must_use]
pub fn ray_vs_aabb(origin: Vec3, direction: Vec3, low: [f32; 3], high: [f32; 3]) -> Option<f32> {
    let (mut t_enter, mut t_exit) = (0.0_f32, f32::INFINITY);
    for axis in 0..3 {
        let (o, d) = (origin[axis], direction[axis]);
        if d.abs() <= f32::EPSILON {
            // Parallel to the slab pair: inside only while the origin already is.
            if o < low[axis] || o > high[axis] {
                return None;
            }
            continue;
        }
        let mut t_near = (low[axis] - o) / d;
        let mut t_far = (high[axis] - o) / d;
        if t_near > t_far {
            std::mem::swap(&mut t_near, &mut t_far);
        }
        t_enter = t_enter.max(t_near);
        t_exit = t_exit.min(t_far);
        if t_enter > t_exit {
            return None;
        }
    }
    (t_exit >= 0.0).then_some(t_enter.max(0.0))
}

/// [`pick_ray_world`]'s real-geometry level trace: the nearest triangle `trace` reports
/// ([`crate::logic::world_trace::WorldTrace::cast`]), resolved to a hex by the hit point's `(x,
/// y)` alone (`z` ignored, matching [`ground_hit`]'s own contract and
/// [`super::hex::world_to_hex_coords`]'s domain note). `None` when the trace hits nothing within
/// `max_distance`, OR when it hits something whose `(x, y)` falls off `grid` entirely (a triangle
/// belonging to geometry the grid does not cover, e.g. scenery outside the tactical area) -- a
/// "hit but no hex" outcome [`ground_hit`] cannot even produce, since it only ever samples points
/// already known to be over a real hex.
/// ⭐ Волна 4 (баг 18, lift): порог «летящего попадания» — насколько точка попадания луча
/// может возвышаться над полом гекса, в который она резолвится, чтобы считаться землёй.
/// Выше — это НАВЕС (мост/этаж над улицей lift): его треугольник горизонтален
/// (нормаль по Z) и висит над ходовым гексом, и клик по земле под ним обязан проходить
/// НАСКВОЗЬ. Стены не страдают: у их треугольников нормаль горизонтальна.
pub const OVERHANG_CLEARANCE: f32 = 1.0;

/// [`pick_ray_world`]'s real-geometry level trace: the nearest triangle `trace` reports
/// ([`crate::logic::world_trace::WorldTrace::cast`]), resolved to a hex by the hit point's `(x,
/// y)` alone (`z` ignored, matching [`ground_hit`]'s own contract and
/// [`super::hex::world_to_hex_coords`]'s domain note). `None` when the trace hits nothing within
/// `max_distance`, OR when it hits something whose `(x, y)` falls off `grid` entirely (a triangle
/// belonging to geometry the grid does not cover, e.g. scenery outside the tactical area) -- a
/// "hit but no hex" outcome [`ground_hit`] cannot even produce, since it only ever samples points
/// already known to be over a real hex.
///
/// ⭐ Волна 4 (баг 18, карта lift): попадание с ГОРИЗОНТАЛЬНОЙ нормалью (|n.z| ≥ 0.7),
/// висящее выше [`OVERHANG_CLEARANCE`] над полом своего гекса, — навес, и трасса
/// проскальзывает под него и ищет следующее пересечение. Замер зонда владельца: вертикальный
/// луч над ходовым гексом 605 lift (пол z=0, рёбра проходимы) встречал мост на z≈5.87 и
/// резолвился в чужой гекс — клики по земле верхнего города умирали. Стены (нормаль
/// горизонтальна) и обычные полы (точка в уровне пола) проходят без изменений — на
/// china_town зонды дают те же гексы, что и прежде.
#[must_use]
pub fn geometry_hit(
    origin: Vec3,
    direction: Vec3,
    trace: &WorldTrace,
    grid: &Grid,
    max_distance: f32,
) -> Option<(f32, usize)> {
    // Проскок навесов: каждый следующий каст стартует сразу за предыдущим попаданием.
    let mut skip_from = 0.0_f32;
    loop {
        let hit = trace.cast(
            (origin + direction * skip_from).to_array(),
            direction.to_array(),
            max_distance - skip_from,
        )?;
        let distance = skip_from + hit.distance;
        let point = origin + direction * distance;
        let hex = grid.world_to_hex(point[0], point[1]);
        let floor_z = hex
            .and_then(|hex| grid.hexes.get(hex))
            .map(|hex| hex.center[2]);
        let overhang = matches!(floor_z, Some(floor_z) if point[2] - floor_z > OVERHANG_CLEARANCE)
            && hit.normal[2].abs() >= 0.7;
        if !overhang {
            let hex = hex?;
            return Some((distance, hex));
        }
        skip_from = distance + 0.01;
        if skip_from >= max_distance {
            return None;
        }
    }
}

/// Ray-marches `origin + direction * t` in steps of `step` up to `max_distance`, looking for the
/// first sample that has reached or passed the floor height of whichever hex its `(x, y)` falls
/// in -- see the module doc's height-field simplification. Returns `(distance, hex)` of the first
/// such sample, or `None` if the march never finds one (the ray never crosses `grid`'s bounds, or
/// only ever samples above every hex's own floor).
///
/// **The FALLBACK path, now** -- [`pick_ray_world`] only reaches this when it has no
/// [`crate::logic::world_trace::WorldTrace`] to trace instead (module doc). Still exported and
/// still exactly what plain [`pick_ray`] always used, unchanged.
///
/// `t = 0` (the ray's own origin) is checked too -- a camera whose eye already sits at or below
/// its current hex's floor (looking distinctly upward from ground level) must not silently miss
/// the very first sample.
#[must_use]
pub fn ground_hit(
    origin: Vec3,
    direction: Vec3,
    grid: &Grid,
    step: f32,
    max_distance: f32,
) -> Option<(f32, usize)> {
    if !step.is_finite() || step <= 0.0 || !max_distance.is_finite() || max_distance < 0.0 {
        return None;
    }
    let mut t = 0.0_f32;
    while t <= max_distance {
        let p = origin + direction * t;
        if let Some(hex) = grid.world_to_hex(p.x, p.y) {
            let floor_z = grid.hexes[hex].center[2];
            if p.z <= floor_z {
                return Some((t, hex));
            }
        }
        t += step;
    }
    None
}

/// Nearest positive intersection distance of `origin + direction * t` with the vertical cylinder
/// of `radius` standing on `base`, from `base.z` to `base.z + height` -- the SIDE wall and both
/// end caps are all tested, so a steeply-downward ray (a tactical camera looking down at a body
/// from above, the common case) still finds the TOP cap rather than sailing past a cylinder whose
/// side wall it never crosses. `direction` need not be normalized; the returned `t` is in
/// `direction`'s own units either way (every caller in this crate hands a normalized direction).
#[must_use]
pub fn ray_vs_vertical_cylinder(
    origin: Vec3,
    direction: Vec3,
    base: Vec3,
    radius: f32,
    height: f32,
) -> Option<f32> {
    let mut best: Option<f32> = None;
    let mut consider = |t: f32| {
        if t >= 0.0 && best.is_none_or(|current| t < current) {
            best = Some(t);
        }
    };

    // Side wall: an infinite cylinder along Z through `base.xy`, clipped to the Z band.
    let ox = origin.x - base.x;
    let oy = origin.y - base.y;
    let (dx, dy) = (direction.x, direction.y);
    let a = dx * dx + dy * dy;
    if a > f32::EPSILON {
        let b = 2.0 * (ox * dx + oy * dy);
        let c = ox * ox + oy * oy - radius * radius;
        let discriminant = b * b - 4.0 * a * c;
        if discriminant >= 0.0 {
            let sqrt_d = discriminant.sqrt();
            for t in [(-b - sqrt_d) / (2.0 * a), (-b + sqrt_d) / (2.0 * a)] {
                if t >= 0.0 {
                    let z = origin.z + direction.z * t;
                    if z >= base.z && z <= base.z + height {
                        consider(t);
                    }
                }
            }
        }
    }

    // Top/bottom caps: intersect the ray with each Z plane, keep it if the hit point is within
    // `radius` of the axis.
    if direction.z.abs() > f32::EPSILON {
        for cap_z in [base.z, base.z + height] {
            let t = (cap_z - origin.z) / direction.z;
            if t >= 0.0 {
                let p = origin + direction * t;
                let (px, py) = (p.x - base.x, p.y - base.y);
                if px * px + py * py <= radius * radius {
                    consider(t);
                }
            }
        }
    }

    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::grid::Hex;

    fn hex_grid(width: usize, height: usize, z: impl Fn(usize, usize) -> f32) -> Grid {
        let mut hexes = Vec::with_capacity(width * height);
        for x in 0..width {
            for y in 0..height {
                hexes.push(Hex {
                    center: crate::logic::hex::hex_to_world(x, y, z(x, y)),
                    costs: [0; 6],
                    property: None,
                });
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

    fn flat_grid(width: usize, height: usize, z: f32) -> Grid {
        hex_grid(width, height, |_, _| z)
    }

    /// The pre-critical-fix search cutoff every synthetic test below was written against -- kept
    /// as a named test constant (not [`MISS_DISTANCE`] itself) so it stays visually distinct from
    /// the miss-report literal at every call site, per [`MISS_DISTANCE`]'s own doc on why the two
    /// must never be silently reunified.
    const TEST_MAX_DISTANCE: f32 = 50.0;

    // -----------------------------------------------------------------------------------------
    // ground_hit
    // -----------------------------------------------------------------------------------------

    #[test]
    fn straight_down_ray_hits_the_hex_directly_beneath_it() {
        let grid = flat_grid(6, 6, 0.0);
        let target = crate::logic::hex::hex_to_world(2, 2, 0.0);
        let origin = Vec3::new(target[0], target[1], 10.0);
        let (distance, hex) =
            ground_hit(origin, Vec3::new(0.0, 0.0, -1.0), &grid, 0.1, MISS_DISTANCE)
                .expect("ray must hit the floor");
        assert!((distance - 10.0).abs() < 0.15, "distance {distance}");
        assert_eq!(Some(hex), grid.index(2, 2));
    }

    #[test]
    fn a_ray_that_only_climbs_never_hits_the_ground() {
        let grid = flat_grid(6, 6, 0.0);
        let origin = Vec3::new(1.0, 1.0, 2.0);
        assert_eq!(
            ground_hit(origin, Vec3::new(0.0, 0.0, 1.0), &grid, 0.1, MISS_DISTANCE),
            None
        );
    }

    #[test]
    fn a_ray_pointed_off_the_grid_entirely_never_hits() {
        let grid = flat_grid(4, 4, 0.0);
        let origin = Vec3::new(-50.0, -50.0, 10.0);
        assert_eq!(
            ground_hit(origin, Vec3::new(0.0, 0.0, -1.0), &grid, 0.1, MISS_DISTANCE),
            None
        );
    }

    // -----------------------------------------------------------------------------------------
    // ray_vs_vertical_cylinder
    // -----------------------------------------------------------------------------------------

    #[test]
    fn a_ray_straight_at_the_cylinders_side_hits_it() {
        let base = Vec3::new(5.0, 5.0, 0.0);
        let origin = Vec3::new(5.0, 0.0, 0.9);
        let direction = Vec3::new(0.0, 1.0, 0.0);
        let distance = ray_vs_vertical_cylinder(origin, direction, base, BODY_PICK_RADIUS, 1.9)
            .expect("must hit the side wall");
        assert!(
            (distance - (5.0 - BODY_PICK_RADIUS)).abs() < 1e-4,
            "{distance}"
        );
    }

    #[test]
    fn a_downward_ray_hits_the_cylinders_top_cap() {
        let base = Vec3::new(0.0, 0.0, 0.0);
        let origin = Vec3::new(0.0, 0.0, 10.0);
        let direction = Vec3::new(0.0, 0.0, -1.0);
        let distance =
            ray_vs_vertical_cylinder(origin, direction, base, BODY_PICK_RADIUS, BODY_PICK_HEIGHT)
                .expect("must hit the top cap");
        assert!(
            (distance - (10.0 - BODY_PICK_HEIGHT)).abs() < 1e-4,
            "{distance}"
        );
    }

    #[test]
    fn a_ray_that_passes_wide_of_the_cylinder_misses() {
        let base = Vec3::new(0.0, 0.0, 0.0);
        let origin = Vec3::new(10.0, 0.0, 0.9);
        let direction = Vec3::new(0.0, 1.0, 0.0);
        assert_eq!(
            ray_vs_vertical_cylinder(origin, direction, base, BODY_PICK_RADIUS, 1.9),
            None
        );
    }

    /// A ray exactly TANGENT to the side wall (`discriminant == 0`, both quadratic roots equal) --
    /// the boundary case between "hits" and "misses wide", pinned so a mutation that turns the
    /// `discriminant >= 0.0` check into `> 0.0` (rejecting the tangent case as a false miss) fails
    /// here. Constructed so the closest approach of the ray's LINE to the axis is exactly `radius`:
    /// origin `(-5, 1, 0.5)`, direction `(1, 0, 0)`, `base` at the world origin, `radius = 1.0` --
    /// the perpendicular distance from `(0,0)` to the line `y = 1` is exactly `1.0`.
    #[test]
    fn a_ray_exactly_tangent_to_the_side_wall_still_registers_a_hit() {
        let base = Vec3::new(0.0, 0.0, 0.0);
        let origin = Vec3::new(-5.0, 1.0, 0.5);
        let direction = Vec3::new(1.0, 0.0, 0.0);
        let distance = ray_vs_vertical_cylinder(origin, direction, base, 1.0, 2.0)
            .expect("a tangent ray must still register a hit, not a miss");
        assert!((distance - 5.0).abs() < 1e-4, "{distance}");
    }

    /// A ray whose ORIGIN already sits inside the cylinder -- not a documented requirement of the
    /// task brief, but a real input this function must not panic or return nonsense on (a body
    /// standing exactly where the cursor ray originates is not impossible). Pins the behaviour this
    /// implementation actually has: it reports the EXIT point (`t > 0`, where the ray crosses back
    /// OUT through the side wall or a cap), not `None` and not `t = 0`. A horizontal ray from the
    /// cylinder's own axis exits through the side wall at exactly `t = radius`.
    #[test]
    fn a_ray_starting_inside_the_cylinder_reports_its_exit_point() {
        let base = Vec3::new(0.0, 0.0, 0.0);
        let origin = Vec3::new(0.0, 0.0, 1.0); // inside: radius 1, height 2, z=1 is mid-height
        let direction = Vec3::new(1.0, 0.0, 0.0);
        let distance = ray_vs_vertical_cylinder(origin, direction, base, 1.0, 2.0)
            .expect("must report the exit point, not None");
        assert!((distance - 1.0).abs() < 1e-4, "{distance}");
    }

    // -----------------------------------------------------------------------------------------
    // ground_hit -- non-finite inputs
    // -----------------------------------------------------------------------------------------

    #[test]
    fn ground_hit_rejects_non_finite_or_non_positive_step_and_max_distance() {
        let grid = flat_grid(4, 4, 0.0);
        let origin = Vec3::new(1.0, 1.0, 10.0);
        let direction = Vec3::new(0.0, 0.0, -1.0);
        for (step, max_distance) in [
            (f32::NAN, TEST_MAX_DISTANCE),
            (0.0, TEST_MAX_DISTANCE),
            (-0.1, TEST_MAX_DISTANCE),
            (0.1, f32::NAN),
            (0.1, f32::INFINITY),
            (0.1, -1.0),
        ] {
            assert_eq!(
                ground_hit(origin, direction, &grid, step, max_distance),
                None,
                "step={step} max_distance={max_distance}"
            );
        }
    }

    // -----------------------------------------------------------------------------------------
    // pick_ray -- priority and the miss fallback
    // -----------------------------------------------------------------------------------------

    #[test]
    fn a_body_standing_between_the_camera_and_the_floor_wins_over_the_hex_beneath_it() {
        let grid = flat_grid(6, 6, 0.0);
        let body_hex = grid.index(3, 3).unwrap();
        let base = Vec3::from_array(grid.hexes[body_hex].center);
        let origin = Vec3::new(base.x, base.y, 10.0);
        let bodies = [BodyCandidate {
            id: 7,
            base: base.to_array(),
        }];
        let pick = pick_ray(
            origin,
            Vec3::new(0.0, 0.0, -1.0),
            &grid,
            &bodies,
            TEST_MAX_DISTANCE,
        );
        assert_eq!(pick.body(), Some(7), "{pick:?}");
        assert_eq!(
            pick.hex(),
            None,
            "hex must not be computed when a body is hit"
        );
    }

    /// Nearest-hit is the correctness property, not "a body is always preferred" -- a body placed
    /// FAR from the ray, with an unrelated hex genuinely nearer, must lose to that hex. A mutation
    /// that changes the comparison to unconditionally prefer `Some(body_hit)` whenever one exists
    /// (dropping the `body_distance <= ground_distance` test) would return the far body here
    /// instead, breaking this test.
    #[test]
    fn a_body_far_off_axis_does_not_shadow_a_genuinely_nearer_hex() {
        let grid = flat_grid(20, 20, 0.0);
        let near_hex = grid.index(2, 2).unwrap();
        let near_center = Vec3::from_array(grid.hexes[near_hex].center);
        let origin = Vec3::new(near_center.x, near_center.y, 5.0);
        // A body far away in X, well outside this ray's path.
        let far_body_hex = grid.index(15, 15).unwrap();
        let bodies = [BodyCandidate {
            id: 99,
            base: grid.hexes[far_body_hex].center,
        }];
        let pick = pick_ray(
            origin,
            Vec3::new(0.0, 0.0, -1.0),
            &grid,
            &bodies,
            TEST_MAX_DISTANCE,
        );
        assert_eq!(pick.hex(), Some(near_hex), "{pick:?}");
        assert_eq!(pick.body(), None);
    }

    #[test]
    fn a_ray_that_hits_nothing_reports_the_miss_distance_fallback_point() {
        let grid = flat_grid(4, 4, -1000.0); // push the floor far out of reach
        let origin = Vec3::new(1.0, 1.0, 5.0);
        let direction = Vec3::new(1.0, 0.0, 0.0); // horizontal: never crosses the (distant) floor
        let pick = pick_ray(origin, direction, &grid, &[], TEST_MAX_DISTANCE);
        match pick {
            Pick::Miss { point } => {
                let expected = origin + direction * MISS_DISTANCE;
                assert!(
                    (Vec3::from_array(point) - expected).length() < 1e-4,
                    "{point:?} != {expected:?}"
                );
            }
            other => panic!("expected a miss, got {other:?}"),
        }
    }

    /// CRITICAL FIX regression: `MISS_DISTANCE` (the miss fallback POINT) and `max_distance` (the
    /// trace's own search CUTOFF) are now independent parameters -- an earlier revision reused
    /// `MISS_DISTANCE` for both, which is exactly what left picking dead at this port's default
    /// camera distance (`MISS_DISTANCE`'s own doc). Pins that a miss's reported point stays at
    /// `origin + direction * MISS_DISTANCE` even when `max_distance` is searched far BEYOND that --
    /// a mutation that reunified the two (e.g. `Pick::Miss { point: origin + direction *
    /// max_distance }`) would move this point and fail here, while
    /// `a_ray_that_hits_nothing_reports_the_miss_distance_fallback_point` above alone (which uses
    /// `max_distance == MISS_DISTANCE`) could not tell the two apart.
    #[test]
    fn the_miss_point_stays_at_miss_distance_even_with_a_much_larger_search_cutoff() {
        let grid = flat_grid(4, 4, -1000.0); // push the floor far out of reach
        let origin = Vec3::new(1.0, 1.0, 5.0);
        let direction = Vec3::new(1.0, 0.0, 0.0);
        let much_larger_cutoff = MISS_DISTANCE * 4.0;
        let pick = pick_ray(origin, direction, &grid, &[], much_larger_cutoff);
        match pick {
            Pick::Miss { point } => {
                let expected = origin + direction * MISS_DISTANCE;
                assert!(
                    (Vec3::from_array(point) - expected).length() < 1e-4,
                    "{point:?} != {expected:?} -- the miss point must not follow max_distance"
                );
            }
            other => panic!("expected a miss, got {other:?}"),
        }
    }

    #[test]
    fn pick_point_and_hex_and_body_accessors_agree_with_the_variant() {
        let grid = flat_grid(4, 4, 0.0);
        let hex = grid.index(1, 1).unwrap();
        let center = grid.hexes[hex].center;
        let pick = Pick::Hex {
            hex,
            point: center,
            distance: 3.0,
        };
        assert_eq!(pick.point(), center);
        assert_eq!(pick.hex(), Some(hex));
        assert_eq!(pick.body(), None);

        let pick = Pick::Body {
            id: 4,
            point: [1.0, 2.0, 3.0],
            distance: 1.0,
        };
        assert_eq!(pick.point(), [1.0, 2.0, 3.0]);
        assert_eq!(pick.hex(), None);
        assert_eq!(pick.body(), Some(4));

        let pick = Pick::Miss {
            point: [9.0, 8.0, 7.0],
        };
        assert_eq!(pick.point(), [9.0, 8.0, 7.0]);
        assert_eq!(pick.hex(), None);
        assert_eq!(pick.body(), None);
    }

    // -----------------------------------------------------------------------------------------
    // pick_ray_world / geometry_hit -- the real-triangle-trace replacement for the height field
    // -----------------------------------------------------------------------------------------

    /// A vertical wall quad standing at world `x = 2`, spanning `y` in `-1..=1` and `z` in `0..=5`
    /// -- tall and wide enough that a shallow, forward-and-down cursor ray aimed at row `y = 0`
    /// cannot pass beside or under it.
    fn wall_at_x_2() -> Vec<[[f32; 3]; 3]> {
        vec![
            [[2.0, -1.0, 0.0], [2.0, 1.0, 0.0], [2.0, 1.0, 5.0]],
            [[2.0, -1.0, 0.0], [2.0, 1.0, 5.0], [2.0, -1.0, 5.0]],
        ]
    }

    /// The headline fix this module exists for: a ray that grazes down toward a hex BEHIND a wall
    /// must land ON the wall's own hex, not sail through to the far one -- the exact failure mode
    /// `oracle/KNOWN_DIVERGENCES.md`'s M5.4 entry measured at `30-66%` of hits on real interior
    /// levels. `origin = (-1, 0, 5)`, `direction = normalize(1, 0, -1)`: with NO wall, this ray's
    /// z reaches the `z = 0` floor exactly over hex `(4, 0)` (elementary geometry, pinned by the
    /// sibling `the_old_height_field_march_has_no_notion_of_the_wall_at_all` test below); the wall
    /// at `x = 2` sits squarely in its path at `z = 2`, well inside the wall's `0..=5` band.
    #[test]
    fn a_ray_toward_a_hex_behind_a_wall_lands_on_the_walls_own_hex_not_the_far_one() {
        let grid = flat_grid(6, 1, 0.0);
        let trace = crate::logic::world_trace::WorldTrace::build(wall_at_x_2());
        let origin = Vec3::new(-1.0, 0.0, 5.0);
        let direction = Vec3::new(1.0, 0.0, -1.0).normalize();
        let pick = pick_ray_world(origin, direction, &grid, Some(&trace), &[], &[], 20.0);
        match pick {
            Pick::Hex { hex, point, .. } => {
                assert_eq!(hex, grid.index(2, 0).unwrap(), "point={point:?}");
                assert!(
                    (point[0] - 2.0).abs() < 1e-3,
                    "the reported point must sit ON the wall, not past it: {point:?}"
                );
            }
            other => panic!("expected a hex hit on the wall, got {other:?}"),
        }
    }

    /// The OLD height-field march (still what plain [`pick_ray`] does) has no representation of
    /// the wall at all -- every hex on this flat grid reports the SAME floor height `z = 0`, so
    /// [`ground_hit`] marches straight past `x = 2` and lands on the far hex, `(4, 0)`. This is not
    /// a bug in [`ground_hit`] (it never claimed to see walls); it is the exact divergence
    /// [`pick_ray_world`] exists to close, pinned here so a regression that makes the two agree for
    /// the wrong reason (e.g. someone "fixing" [`ground_hit`] to notice walls that are not floor
    /// height changes) would be caught by this test disagreeing with the one above.
    #[test]
    fn the_old_height_field_march_has_no_notion_of_the_wall_at_all() {
        let grid = flat_grid(6, 1, 0.0);
        let origin = Vec3::new(-1.0, 0.0, 5.0);
        let direction = Vec3::new(1.0, 0.0, -1.0).normalize();
        let pick = pick_ray(origin, direction, &grid, &[], 20.0);
        match pick {
            Pick::Hex { hex, .. } => assert_eq!(hex, grid.index(4, 0).unwrap()),
            other => panic!("expected a hex hit on the far side, got {other:?}"),
        }
    }

    /// `world_trace: None` must behave EXACTLY like plain [`pick_ray`] (the same [`ground_hit`]
    /// fallback) -- the explicit "geometry unavailable" branch the task brief asked this module to
    /// keep rather than silently drop, per [`crate::logic::world_trace::WorldTrace::is_empty`]'s
    /// own doc.
    #[test]
    fn pick_ray_world_without_a_trace_matches_plain_pick_ray_exactly() {
        let grid = flat_grid(6, 1, 0.0);
        let origin = Vec3::new(-1.0, 0.0, 5.0);
        let direction = Vec3::new(1.0, 0.0, -1.0).normalize();
        let with_none = pick_ray_world(origin, direction, &grid, None, &[], &[], 20.0);
        let legacy = pick_ray(origin, direction, &grid, &[], 20.0);
        assert_eq!(with_none, legacy);
    }

    /// The SAME fallback must trigger for an explicitly EMPTY trace (a level whose `general/basis`
    /// resolved to zero triangles), not just a bare `None` -- [`WorldTrace::is_empty`]'s own doc:
    /// "geometry unavailable" is a real, not hypothetical, case.
    #[test]
    fn pick_ray_world_with_an_empty_trace_also_falls_back() {
        let grid = flat_grid(6, 1, 0.0);
        let empty_trace = crate::logic::world_trace::WorldTrace::build(Vec::new());
        let origin = Vec3::new(-1.0, 0.0, 5.0);
        let direction = Vec3::new(1.0, 0.0, -1.0).normalize();
        let with_empty =
            pick_ray_world(origin, direction, &grid, Some(&empty_trace), &[], &[], 20.0);
        let legacy = pick_ray(origin, direction, &grid, &[], 20.0);
        assert_eq!(with_empty, legacy);
    }

    /// A body between the camera and a real wall must still win the nearest-hit comparison, same
    /// as it always did against the height field -- [`pick_ray_world`] must not have quietly
    /// dropped that priority rule while gaining a real geometry trace.
    #[test]
    fn a_body_still_wins_over_a_nearer_real_wall_hit_when_it_is_closer() {
        let grid = flat_grid(6, 1, 0.0);
        let trace = crate::logic::world_trace::WorldTrace::build(wall_at_x_2());
        let origin = Vec3::new(-1.0, 0.0, 5.0);
        let direction = Vec3::new(1.0, 0.0, -1.0).normalize();
        // The wall hit lands at t ~= 3*sqrt(2) ~= 4.24; put a body well short of that, at t ~= 1.
        let body_point = origin + direction * 1.0;
        let bodies = [BodyCandidate {
            id: 3,
            base: (body_point - Vec3::new(0.0, 0.0, BODY_PICK_HEIGHT * 0.5)).to_array(),
        }];
        let pick = pick_ray_world(origin, direction, &grid, Some(&trace), &bodies, &[], 20.0);
        assert_eq!(pick.body(), Some(3), "{pick:?}");
    }

    // -----------------------------------------------------------------------------------------
    // ⭐ Волна 4: kind 4 (named objects) и проскок навесов
    // -----------------------------------------------------------------------------------------

    /// AABB терминала у стены: фронт нависает над гексом (12,3), кадр камеры смотрит на
    /// фронт, а не на пол под ним — kind 4 ловится любым пикселем фронта.
    fn console_object(id: u32) -> ObjectCandidate {
        ObjectCandidate {
            id,
            low: [11.6, 2.8, 0.0],
            high: [12.4, 3.4, 2.0],
        }
    }

    #[test]
    fn a_ray_at_an_objects_front_face_reports_the_named_object() {
        let grid = flat_grid(6, 6, 0.0);
        let origin = Vec3::new(12.0, -4.0, 1.0);
        let direction = Vec3::new(0.0, 1.0, 0.0);
        let pick = pick_ray_world(
            origin,
            direction,
            &grid,
            None,
            &[],
            &[console_object(7)],
            TEST_MAX_DISTANCE,
        );
        assert_eq!(pick.named(), Some(7), "{pick:?}");
        assert_eq!(pick.hex(), None, "kind 4 гекс не вычисляет");
        assert!(
            (pick.point()[1] - 2.8).abs() < 1e-4,
            "точка на фронте: {pick:?}"
        );
    }

    #[test]
    fn an_object_behind_the_camera_or_far_off_axis_does_not_shadow_the_ground() {
        let grid = flat_grid(6, 6, 0.0);
        // Наклонный вниз луч, пересекающий пол сетки на y = 0 (внутри 6x6).
        let origin = Vec3::new(3.0, -4.0, 1.0);
        let direction = Vec3::new(0.0, 1.0, -0.25);
        // Объект ЗА началом луча (луч уходит в +y, коробка в -y) — не попадает вовсе.
        let behind = ObjectCandidate {
            id: 1,
            low: [2.6, -6.4, 0.0],
            high: [3.4, -5.8, 2.0],
        };
        let pick = pick_ray_world(
            origin,
            direction,
            &grid,
            None,
            &[],
            &[behind],
            TEST_MAX_DISTANCE,
        );
        assert!(matches!(pick, Pick::Hex { .. }), "{pick:?}");

        // Коробка далеко в стороне от луча (x 0..1 против луча на x = 3): пол побеждает.
        let far = ObjectCandidate {
            id: 2,
            low: [0.1, 5.6, 0.0],
            high: [0.9, 6.4, 2.0],
        };
        let pick = pick_ray_world(
            origin,
            direction,
            &grid,
            None,
            &[],
            &[far],
            TEST_MAX_DISTANCE,
        );
        assert!(matches!(pick, Pick::Hex { .. }), "{pick:?}");
    }

    #[test]
    fn a_nearer_body_beats_a_named_object_and_both_beat_the_ground() {
        let grid = flat_grid(6, 6, 0.0);
        let origin = Vec3::new(12.0, -4.0, 1.0);
        let direction = Vec3::new(0.0, 1.0, 0.0);
        // Тело ближе объекта: побеждает тело (kind 3).
        let bodies = [BodyCandidate {
            id: 3,
            base: [12.0, -2.0, 0.0],
        }];
        let pick = pick_ray_world(
            origin,
            direction,
            &grid,
            None,
            &bodies,
            &[console_object(7)],
            TEST_MAX_DISTANCE,
        );
        assert_eq!(pick.body(), Some(3), "{pick:?}");

        // Убираем тело — побеждает объект (kind 4 выше ground при равном приоритете
        // ближайшего попадания: фронт объекта ближе пола за ним).
        let pick = pick_ray_world(
            origin,
            direction,
            &grid,
            None,
            &[],
            &[console_object(7)],
            TEST_MAX_DISTANCE,
        );
        assert_eq!(pick.named(), Some(7), "{pick:?}");
    }

    #[test]
    fn ray_vs_aabb_covers_hit_miss_inside_and_parallel() {
        let low = [0.0, 0.0, 0.0];
        let high = [2.0, 2.0, 2.0];
        // Во фронт.
        assert_eq!(
            ray_vs_aabb(
                Vec3::new(1.0, -5.0, 1.0),
                Vec3::new(0.0, 1.0, 0.0),
                low,
                high
            ),
            Some(5.0)
        );
        // Мимо.
        assert_eq!(
            ray_vs_aabb(
                Vec3::new(5.0, -5.0, 1.0),
                Vec3::new(0.0, 1.0, 0.0),
                low,
                high
            ),
            None
        );
        // Изнутри — луч уже в коробке, попадание в момент t = 0.
        assert_eq!(
            ray_vs_aabb(
                Vec3::new(1.0, 1.0, 1.0),
                Vec3::new(0.0, 1.0, 0.0),
                low,
                high
            ),
            Some(0.0)
        );
        // Параллельно грани мимо коробки.
        assert_eq!(
            ray_vs_aabb(
                Vec3::new(5.0, 1.0, 1.0),
                Vec3::new(0.0, 1.0, 0.0),
                low,
                high
            ),
            None
        );
        // Слегка наклонный луч, считающий то же пересечение в своих единицах.
        let hit = ray_vs_aabb(
            Vec3::new(1.0, -5.0, 1.0),
            Vec3::new(0.0, 1.0, 0.1),
            low,
            high,
        )
        .expect("наклонный луч попадает");
        assert!((hit - 5.0).abs() < 0.1, "{hit}");
    }

    #[test]
    fn a_horizontal_hit_high_above_the_floor_is_skipped_as_an_overhang() {
        // Навес-мост: горизонтальная плита z 5..6 над полом z=0 (гекс (2,2) сетки 6x6).
        let deck = vec![
            [[0.0, 0.0, 6.0], [4.0, 4.0, 6.0], [4.0, 0.0, 6.0]],
            [[0.0, 0.0, 6.0], [0.0, 4.0, 6.0], [4.0, 4.0, 6.0]],
        ];
        let grid = flat_grid(6, 6, 0.0);
        let origin = Vec3::new(
            grid.hexes[grid.index(2, 2).unwrap()].center[0],
            grid.hexes[grid.index(2, 2).unwrap()].center[1],
            30.0,
        );
        let down = Vec3::new(0.0, 0.0, -1.0);
        // geometry_hit проскальзывает под плитой... на этом синтетическом луче под плитой
        // пола нет — ответ None, а НЕ «плита».
        let deck_only = crate::logic::world_trace::WorldTrace::build(deck.clone());
        assert_eq!(geometry_hit(origin, down, &deck_only, &grid, 100.0), None);
        // ...а пол под плитой ловится и возвращается.
        let floor = vec![
            [[-10.0, -10.0, 0.0], [10.0, 10.0, 0.0], [10.0, -10.0, 0.0]],
            [[-10.0, -10.0, 0.0], [-10.0, 10.0, 0.0], [10.0, 10.0, 0.0]],
        ];
        let both = crate::logic::world_trace::WorldTrace::build(
            deck.into_iter()
                .chain(floor)
                .collect::<Vec<[[f32; 3]; 3]>>(),
        );
        let (distance, hex) =
            geometry_hit(origin, down, &both, &grid, 100.0).expect("пол под мостом ловится");
        assert_eq!(hex, grid.index(2, 2).unwrap());
        assert!((distance - 30.0).abs() < 0.1, "пол на z=0: {distance}");
    }

    /// `geometry_hit` on its own: a hit point whose `(x, y)` falls OFF the grid entirely (geometry
    /// belonging to scenery outside the tactical area) must report `None`, the "hit but no hex"
    /// outcome plain [`ground_hit`] cannot produce (it only ever samples points already known to
    /// sit over a real hex).
    #[test]
    fn geometry_hit_is_none_when_the_hit_points_xy_falls_off_the_grid() {
        let grid = flat_grid(3, 3, 0.0);
        // A wall far outside the 3x3 grid's own bounds.
        let far_wall = vec![
            [[50.0, -1.0, 0.0], [50.0, 1.0, 0.0], [50.0, 1.0, 5.0]],
            [[50.0, -1.0, 0.0], [50.0, 1.0, 5.0], [50.0, -1.0, 5.0]],
        ];
        let trace = crate::logic::world_trace::WorldTrace::build(far_wall);
        let origin = Vec3::new(-1.0, 0.0, 5.0);
        let direction = Vec3::new(1.0, 0.0, 0.0);
        assert_eq!(geometry_hit(origin, direction, &trace, &grid, 100.0), None);
    }
}
