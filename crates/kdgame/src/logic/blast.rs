//! M7.0c: a thrown grenade and the blast it delivers TO LIVING BODIES.
//!
//! The arithmetic already exists and is not re-implemented here; this module is the wiring, the
//! same way [`super::attack`] is the wiring for a shot:
//!
//! ```text
//! grenade::max_throw_distance     -- may this body reach that far at all?
//! grenade::throw_accuracy_percent -- how much the scatter circle SHRINKS by
//! grenade::scatter_landing        -- where inside that circle it actually falls (two draws)
//! explosion::Blast::from_grenade  -- the radius and the two damage entries it carries
//! explosion::body_falloff         -- how much of the blast survives the gap to each body
//! damage::route                   -- what each surviving damage entry is worth
//! health::Health::apply_delta     -- where it lands
//! damage::tears_the_body_apart    -- and whether the body comes apart
//! ```
//!
//! Wired into the running game by `level::scene::GameScene::throw_between`, which the `V` key and
//! `AiWorld::fire` (through `GameScene::fire_between`, when the hands hold a grenade) both reach.
//!
//! ⚠️ **Two different falloff curves exist and they are NOT interchangeable.**
//! [`super::explosion::falloff`] is the OBJECT curve (a fixed one-metre plateau) and is what
//! [`super::explosion::Blast::breaks_body`] uses when deciding whether scenery gives way.
//! [`super::explosion::body_falloff`] is the LIVING-BODY curve (a plateau of one third of the
//! blast radius, then an inverse cube) and is the only one this module may use. Both were
//! disassembled separately -- see `explosion`'s own notes.

use super::attack;
use super::damage::{self, DamageOutcome, Resistances};
use super::explosion::{self, Blast};
use super::grenade;
use super::health::Health;
use super::items::DamageType;
use super::rng::Lehmer;
use super::unit_inv::UnitInv;

/// Why the throw was rejected. None of these branches touch the PRNG.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ThrowRejected {
    /// The target is beyond the maximum throw distance for this body.
    OutOfRange { max: f32, asked: f32 },
}

/// The outcome of a resolved throw.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThrowResolved {
    /// [`grenade::throw_accuracy_percent`], `0..=100`. It does NOT decide hit or miss -- see
    /// [`resolve_throw`].
    pub accuracy_percent: i32,
    /// The radius of the circle the landing point was drawn from: [`grenade::scatter_radius`]
    /// shrunk by `1 - accuracy_percent * 0.01f`. Zero for a certain throw.
    pub scatter_radius: f32,
    /// Where the grenade ended up. Equal to the aim point only when `scatter_radius` is zero.
    pub landing: [f32; 3],
}

/// Resolve a single grenade throw from intent to landing -- `ThrowActivity` slot `0xD`
/// (`sub_5BC750` at `0x5BC85B..0x5BC89A`) with `sub_5AE600`'s accuracy term folded in.
///
/// # There is no hit roll, and the port used to think there was
///
/// The previous revision of this function rolled [`attack::hits`] against the accuracy percentage
/// and reported `OnAim` or `Scattered`, marked INFERENCE because nothing proved grenades went
/// through the shot's comparison. They do not. `sub_527310`'s answer is scaled by `0.01f`
/// (`0x5B7114`, `mulss xmm0, [0x6822ec]` -- the same constant [`attack::hit_probability`] carries),
/// stored on the activity, and used to SHRINK the scatter circle:
/// `radius * (1.0f - p)` at `0x5BC872`. Nothing compares it to a draw.
///
/// ⇒ every throw scatters; a perfect throw scatters by zero. See [`grenade`]'s module doc for the
/// full disassembly and for both call sites that build the activity.
///
/// # PRNG cost
///
/// Exactly **two draws** on a throw that happens, both inside [`grenade::scatter_landing`], and
/// **none at all** when the throw is rejected for range. That count does not depend on the accuracy:
/// there is no short circuit for a certain throw, unlike [`attack::hits`].
///
/// `distance` is measured from the THROWER's own position to the aim point -- both `sub_5BC750`
/// (for the scatter) and `sub_5B6E20`/`sub_567EE0` (for the accuracy) call `sub_546990` on the
/// throwing entity and measure to the aim, so the two formulas are fed the same number.
pub fn resolve_throw(
    inv: &UnitInv,
    dexterity: i32,
    strength: i32,
    distance: f32,
    aim: [f32; 3],
    rng: &mut Lehmer,
) -> Result<ThrowResolved, ThrowRejected> {
    let max = grenade::max_throw_distance(inv, strength);
    if distance > max {
        return Err(ThrowRejected::OutOfRange {
            max,
            asked: distance,
        });
    }

    let accuracy_percent = grenade::throw_accuracy_percent(inv, dexterity, distance);
    // `sub_527310`'s integer percentage turned into the activity's `+0x24` -- the SAME `* 0.01f`
    // the shot path uses, which is why it is borrowed rather than written out again.
    let probability = attack::hit_probability(accuracy_percent);
    let scatter_radius = grenade::effective_scatter_radius(inv, dexterity, distance, probability);
    let landing = grenade::scatter_landing(aim, scatter_radius, rng);

    Ok(ThrowResolved {
        accuracy_percent,
        scatter_radius,
        landing,
    })
}

/// One living body that a blast might reach.
///
/// ⚠️ **PORT ASSUMPTION: armour is NOT carried here and is NOT applied to blast damage.** The
/// recon of `sub_401760` (the per-entity blast loop) found the body-falloff and the three
/// damage entries but no step that reads armour fields. Whether the original applies armour
/// to explosion damage through some other path is unresolved; this struct deliberately omits
/// armour so the port does not invent a multiplier it cannot prove.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlastTarget {
    pub id: u32,
    pub position: [f32; 3],
    pub resistances: Resistances,
    pub health: Health,
}

/// What the blast did to one body. Bodies outside the blast radius do not appear in the
/// result at all.
#[derive(Debug, Clone, PartialEq)]
pub struct BlastHit {
    pub id: u32,
    pub distance: f32,
    /// [`explosion::body_falloff`] at this distance.
    pub falloff: f32,
    /// Total health points removed across all delivered damage entries.
    pub health_lost: i32,
    pub health_after: Health,
    pub died: bool,
    pub torn_apart: bool,
}

// No "unmodelled pools" field here, deliberately. A blast delivers only the kinds in
// `explosion::DELIVERED_KINDS` -- `1`, `5`, `6`, i.e. strike, explosive and flame -- and
// `damage::route` sends ALL THREE to the health pool (flame after resistance, the other two
// straight). `DamageOutcome::UnmodelledPool` is therefore unreachable down this path, so a field
// for it could only ever be empty. Shock and electric reach a body some other way, if at all; when
// that path is found it belongs wherever it is found, not here as an always-empty vector.

/// Map a numeric damage kind code to its [`DamageType`].
///
/// The codes come from the documented `damage::route` switch: 1, 3, 5 go to health without
/// resistance, 6 goes to health with resistance, 2 and 4 go to unmodelled pools. Everything
/// else, including 0, maps to [`DamageType::None`] or [`DamageType::Unknown`].
fn damage_type_of_kind(kind: i32) -> DamageType {
    match kind {
        0 => DamageType::None,
        1 => DamageType::Strike,
        2 => DamageType::Shock,
        3 => DamageType::Energy,
        4 => DamageType::Electric,
        5 => DamageType::Explosive,
        6 => DamageType::Flame,
        _ => DamageType::Unknown,
    }
}

/// Deliver a blast to a set of living bodies.
///
/// Each target is processed independently, in the order given. The distance is measured to the
/// target's **point** rather than to a bounding box -- whether the original measures to the
/// point or to the box is unresolved by recon; the `distance_to_box` function is called with
/// the same `low` and `high` arguments to preserve the original's accumulation order
/// (`y, x, z`), but the degenerate zero-size box means the result is Euclidean distance to
/// the point. This is a port assumption, not recovered behaviour.
#[must_use]
pub fn deliver(blast: &Blast, inv: &UnitInv, targets: &[BlastTarget]) -> Vec<BlastHit> {
    let mut hits = Vec::new();

    for target in targets {
        // PORT ASSUMPTION: measuring to the point, not to a bounding box. The original's
        // ordering of the y, x, z accumulation is preserved via distance_to_box, but with
        // low == high the box is degenerate.
        let distance = explosion::distance_to_box(blast.point, target.position, target.position);
        if !explosion::reaches(distance, blast.radius) {
            continue;
        }

        let factor = explosion::body_falloff(distance, blast.radius);

        let mut health_lost: i32 = 0;

        for &(kind, entry_amount) in &blast.damage {
            if !explosion::delivers_kind(kind) {
                continue;
            }

            let amount = entry_amount * factor;
            let damage_type = damage_type_of_kind(kind);
            let outcome = damage::route(amount, damage_type, target.resistances);

            match outcome {
                DamageOutcome::Health(points) => health_lost += points,
                // Unreachable on this path -- see the note under `BlastHit`. Matched explicitly
                // rather than with a wildcard so that widening `DELIVERED_KINDS`, or changing what
                // `route` does with a delivered kind, makes this arm visible instead of silently
                // swallowing damage.
                DamageOutcome::UnmodelledPool { .. } | DamageOutcome::Nothing => {}
            }
        }

        let mut health_after = target.health;
        health_after.apply_delta(-health_lost);
        let died = health_after.is_dead();
        let torn_apart = damage::tears_the_body_apart(health_lost, inv);

        hits.push(BlastHit {
            id: target.id,
            distance,
            falloff: factor,
            health_lost,
            health_after,
            died,
            torn_apart,
        });
    }

    hits
}
