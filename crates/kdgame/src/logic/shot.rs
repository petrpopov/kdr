//! M6.3: where a shot's ray STARTS, what mask it carries, and what stands in its way -- the
//! line-of-fire half of the original's `ShotTracer`.
//!
//! # The same tracer as the cursor, with a different mask
//!
//! The original has ONE ray-tracing class and six places that build it (`sub_4993C0`); the tactical
//! cursor and the line of fire are two of them, and they differ ONLY in the mask they pass. The
//! cursor's `103` was already recovered (recon note `0x55D980`, and this crate's own
//! [`super::pick`] is built on it); the shot's is `128`, read directly off its construction site
//! `sub_4993C0(tracer, node, origin, dir, 0, 128)` in `sub_5BDE90` (recon note `0x5BDE90`).
//!
//! Bit for bit the two are near-opposites, which is why [`TracerMask`] exists at all rather than a
//! bare `u32` constant -- the decoding is the interesting part:
//!
//! | bit | meaning (`sub_4993C0` unpacks it into `+96..+101`) | cursor `103` | shot `128` |
//! |---|---|---|---|
//! | `0x01` | count the roof | yes | **no** |
//! | `0x02` | only bodies whose team is non-zero | yes | **no** |
//! | `0x04` | do NOT trace sprites | yes | **no** |
//! | `0x20` | skip `sub_546BC0` bodies | yes | **no** |
//!
//! Every one of the shot mask's unpacked booleans is CLEAR: a bullet notices bodies the cursor
//! deliberately ignores, and ignores the roof the cursor deliberately counts.
//!
//! The traversal (`sub_5208F0`) then reads the RAW mask a second time out of `+104` and builds a
//! separate flag word for the level-geometry query's virtual call -- `0x10 -> 1`, `0x40 -> 8`,
//! `0x80 -> 2`. That is a third, independent channel: the shot's `0x80` and the cursor's `0x40` are
//! not among the `+96..+101` booleans at all. [`TracerMask::level_query_flags`] reproduces it,
//! because a future session wiring the real geometry query needs the distinction and it is cheap to
//! carry now, while the evidence is fresh.
//!
//! # Where the ray starts
//!
//! `Person` vtable slot 5 (`sub_444CB0`) resolves the bone named `Bip01 R Hand` and pushes a local
//! point through TWO matrices in order: that bone's own local matrix, then the body's world matrix
//! (`sub_4B6890` is a 4x4 point transform with a `w` divide). [`muzzle_world`] is exactly that
//! chain.
//!
//! That the local point is `weapons.txt`'s own `barrel` column is an INFERENCE, not a traced
//! dataflow -- `sub_444CB0` has zero direct callers (vtable dispatch only), so recon could not walk
//! a value into it. It does line up with the one measurement this project already had from the data
//! side: all 49 shipped weapon skins share the single bone `Bip01 R Hand`, which is precisely the
//! bone this code names.
//!
//! # Where the ray AIMS -- deliberately not decided here
//!
//! [`line_of_fire`] takes the aim point as a PARAMETER. The original derives it from `people.txt`'s
//! `shot_bone`, which is a comma-separated LIST of bones (`Bip01 Spine2,Bip01 Head` on 164 of 166
//! shipped rows) tokenized into the type record at `+220` with its count at `+412`, then resolved to
//! skeleton bone indices once per body at spawn by the `HumanEntity` constructor `sub_511990`. What
//! recon could NOT find is the consumer: nothing was located that turns those resolved indices into
//! a world-space aim point at the moment of the shot (recon note `0x5BDE90`, status `partial`).
//!
//! Inventing one here would repeat a mistake this port already made once and recorded as a
//! divergence -- [`super::vision::sample_points`]'s two-point stand-in is a port invention, not a
//! recovered set. So this module takes the point from its caller and says so, and the day the
//! consumer is found, only the caller changes.

use glam::{Mat4, Vec3};

use super::pick::{ray_vs_vertical_cylinder, BodyCandidate, BODY_PICK_HEIGHT, BODY_PICK_RADIUS};
use super::world_trace::WorldTrace;

/// The mask `sub_5BDE90` builds the line-of-fire tracer with -- see the module doc's table.
pub const LINE_OF_FIRE_MASK: u32 = 128;

/// The mask `sub_55D980` builds the CURSOR tracer with, kept here next to its sibling so the two
/// can be compared (and tested) in one place. [`super::pick`] is this port's implementation of that
/// one.
pub const CURSOR_MASK: u32 = 103;

/// One `ShotTracer` construction mask, decoded. `sub_4993C0` unpacks the low bits into the tracer's
/// own `+96..+101` booleans and ALSO keeps the raw value at `+104`, which the traversal reads again
/// for a different purpose ([`Self::level_query_flags`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TracerMask(pub u32);

impl TracerMask {
    /// `+96` (`mask & 1`): whether roof geometry is a candidate at all.
    #[must_use]
    pub const fn counts_roof(self) -> bool {
        self.0 & 0x01 != 0
    }

    /// `+97` (`mask & 2`): restrict body candidates to those with a non-zero team.
    #[must_use]
    pub const fn only_teamed_bodies(self) -> bool {
        self.0 & 0x02 != 0
    }

    /// `+98` (`mask & 4`): note the INVERTED sense, which is the original's own -- the bit being
    /// SET means sprites are NOT traced.
    #[must_use]
    pub const fn skips_sprites(self) -> bool {
        self.0 & 0x04 != 0
    }

    /// `+101` (`mask & 0x20`): skip bodies `sub_546BC0` rejects. What that predicate tests was not
    /// recovered; the bit itself is.
    #[must_use]
    pub const fn skips_rejected_bodies(self) -> bool {
        self.0 & 0x20 != 0
    }

    /// The SEPARATE flag word `sub_5208F0` derives from the raw mask for the level-geometry query:
    /// `0x10 -> 1`, `0x40 -> 8`, `0x80 -> 2`. Independent of the booleans above -- see the module
    /// doc.
    ///
    /// One conditional term of the original's own word is NOT reproduced: when `mask & 1` is set it
    /// may additionally OR in `4`, depending on a runtime query (`sub_403F60`) recon did not
    /// resolve. Neither shipped mask this module names reaches that term with a known answer, and
    /// guessing it would put a bit into a flag word on evidence this port does not have.
    #[must_use]
    pub const fn level_query_flags(self) -> u32 {
        let mut flags = 0;
        if self.0 & 0x10 != 0 {
            flags |= 1;
        }
        if self.0 & 0x40 != 0 {
            flags |= 8;
        }
        if self.0 & 0x80 != 0 {
            flags |= 2;
        }
        flags
    }
}

/// The muzzle in world space: `barrel_local` pushed through the weapon bone's LOCAL matrix and then
/// the body's WORLD matrix, in that order -- `sub_444CB0`'s own two `sub_4B6890` calls (module doc).
///
/// Taking both matrices as parameters keeps this module free of any dependency on the skinning/
/// render layer that owns them: `logic` never imports from `level`, and a bone matrix is exactly the
/// kind of value that lives up there.
#[must_use]
pub fn muzzle_world(body_world: Mat4, weapon_bone_local: Mat4, barrel_local: Vec3) -> Vec3 {
    body_world.transform_point3(weapon_bone_local.transform_point3(barrel_local))
}

/// What, if anything, stands between the muzzle and the aim point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LineOfFire {
    /// Nothing blocks the segment -- `distance` is its full length.
    Clear { distance: f32 },
    /// Another body's pick cylinder is crossed first. `id` is the caller's own
    /// [`BodyCandidate::id`].
    BlockedByBody { id: u32, point: Vec3, distance: f32 },
    /// Static level geometry is crossed first.
    BlockedByGeometry { point: Vec3, distance: f32 },
}

impl LineOfFire {
    /// Whether the shot reaches its aim point.
    #[must_use]
    pub const fn is_clear(&self) -> bool {
        matches!(self, LineOfFire::Clear { .. })
    }
}

/// Traces the segment `muzzle -> aim` and reports the FIRST thing it crosses.
///
/// `bodies` must exclude both the shooter and the intended target: the original's shot mask does
/// not filter bodies by team or by anything else (module doc), so this function cannot tell which
/// of its candidates the caller considers "the target" -- the shooter's own cylinder would
/// otherwise block every shot it fires, and the target's would report itself as its own obstacle.
///
/// `world_trace` is optional and an EMPTY trace is treated as absent, matching
/// [`super::vision::body_visible`]'s own handling: a level whose `general/basis` never loaded is a
/// real case, and answering "clear" from the body candidates alone is better than panicking. Unlike
/// vision, there is no coarse grid fallback here -- a bullet's path is not a hex-to-hex question.
///
/// A degenerate segment (aim == muzzle) is [`LineOfFire::Clear`] with distance `0`; there is nothing
/// between a point and itself.
#[must_use]
pub fn line_of_fire(
    muzzle: Vec3,
    aim: Vec3,
    world_trace: Option<&WorldTrace>,
    bodies: &[BodyCandidate],
) -> LineOfFire {
    let offset = aim - muzzle;
    let distance = offset.length();
    if distance <= f32::EPSILON {
        return LineOfFire::Clear { distance: 0.0 };
    }
    let direction = offset / distance;

    let body_hit = bodies
        .iter()
        .filter_map(|body| {
            ray_vs_vertical_cylinder(
                muzzle,
                direction,
                Vec3::from_array(body.base),
                BODY_PICK_RADIUS,
                BODY_PICK_HEIGHT,
            )
            .filter(|t| *t < distance)
            .map(|t| (body.id, t))
        })
        .min_by(|(_, a), (_, b)| a.total_cmp(b));

    let geometry_hit = world_trace
        .filter(|trace| !trace.is_empty())
        .and_then(|trace| trace.cast(muzzle.to_array(), direction.to_array(), distance))
        .map(|hit| hit.distance)
        .filter(|t| *t < distance);

    match (body_hit, geometry_hit) {
        (Some((id, body_t)), Some(geometry_t)) if body_t <= geometry_t => {
            LineOfFire::BlockedByBody {
                id,
                point: muzzle + direction * body_t,
                distance: body_t,
            }
        }
        (_, Some(geometry_t)) => LineOfFire::BlockedByGeometry {
            point: muzzle + direction * geometry_t,
            distance: geometry_t,
        },
        (Some((id, body_t)), None) => LineOfFire::BlockedByBody {
            id,
            point: muzzle + direction * body_t,
            distance: body_t,
        },
        (None, None) => LineOfFire::Clear { distance },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The two shipped masks, decoded field by field. This is the whole point of having recovered
    /// `128`: it is not "the cursor's mask with a tweak", it is its opposite on every unpacked bit.
    #[test]
    fn the_shot_mask_is_the_cursors_opposite_on_every_unpacked_bit() {
        let cursor = TracerMask(CURSOR_MASK);
        let shot = TracerMask(LINE_OF_FIRE_MASK);

        assert!(cursor.counts_roof());
        assert!(cursor.only_teamed_bodies());
        assert!(cursor.skips_sprites());
        assert!(cursor.skips_rejected_bodies());

        assert!(!shot.counts_roof());
        assert!(!shot.only_teamed_bodies());
        assert!(!shot.skips_sprites());
        assert!(!shot.skips_rejected_bodies());
    }

    /// The third channel: `0x40` (cursor) and `0x80` (shot) are not among the unpacked booleans and
    /// produce different level-query flags.
    #[test]
    fn the_level_query_flags_are_a_separate_channel() {
        assert_eq!(TracerMask(CURSOR_MASK).level_query_flags(), 8);
        assert_eq!(TracerMask(LINE_OF_FIRE_MASK).level_query_flags(), 2);
        // `0x10` is the only other term this port reproduces, and neither shipped mask sets it.
        assert_eq!(TracerMask(0x10).level_query_flags(), 1);
        assert_eq!(TracerMask(0).level_query_flags(), 0);
    }

    fn body(id: u32, base: [f32; 3]) -> BodyCandidate {
        BodyCandidate { id, base }
    }

    #[test]
    fn an_empty_field_of_fire_is_clear_at_the_full_distance() {
        let shot = line_of_fire(Vec3::ZERO, Vec3::new(10.0, 0.0, 0.0), None, &[]);
        match shot {
            LineOfFire::Clear { distance } => assert!((distance - 10.0).abs() < 1e-5),
            other => panic!("expected a clear shot, got {other:?}"),
        }
        assert!(shot.is_clear());
    }

    /// A body standing on the line blocks it, and the reported point is on the NEAR side of its
    /// cylinder -- not its centre.
    #[test]
    fn a_body_on_the_line_blocks_the_shot() {
        // Cylinder radius 0.5 around x = 4, so the near wall is at x = 3.5.
        let bodies = [body(7, [4.0, 0.0, -0.5])];
        match line_of_fire(Vec3::ZERO, Vec3::new(10.0, 0.0, 0.0), None, &bodies) {
            LineOfFire::BlockedByBody { id, distance, .. } => {
                assert_eq!(id, 7);
                assert!(
                    (distance - 3.5).abs() < 1e-3,
                    "expected the near wall at 3.5, got {distance}"
                );
            }
            other => panic!("expected a body block, got {other:?}"),
        }
    }

    /// A body standing BEYOND the aim point is not in the way -- the trace is a segment, not an
    /// infinite ray.
    #[test]
    fn a_body_past_the_aim_point_does_not_block() {
        let bodies = [body(7, [20.0, 0.0, -0.5])];
        assert!(line_of_fire(Vec3::ZERO, Vec3::new(10.0, 0.0, 0.0), None, &bodies).is_clear());
    }

    /// Two bodies on the line: the NEARER one is reported, not whichever the caller listed first.
    #[test]
    fn the_nearest_of_several_bodies_is_the_one_reported() {
        let bodies = [body(1, [8.0, 0.0, -0.5]), body(2, [3.0, 0.0, -0.5])];
        match line_of_fire(Vec3::ZERO, Vec3::new(12.0, 0.0, 0.0), None, &bodies) {
            LineOfFire::BlockedByBody { id, .. } => assert_eq!(id, 2),
            other => panic!("expected a body block, got {other:?}"),
        }
    }

    /// A body standing off to the side of the line is not in the way either.
    #[test]
    fn a_body_beside_the_line_does_not_block() {
        let bodies = [body(7, [4.0, 3.0, -0.5])];
        assert!(line_of_fire(Vec3::ZERO, Vec3::new(10.0, 0.0, 0.0), None, &bodies).is_clear());
    }

    /// A shot at one's own position is clear at zero distance rather than dividing by zero.
    #[test]
    fn a_degenerate_segment_is_clear_at_zero_distance() {
        let at = Vec3::new(3.0, 4.0, 5.0);
        assert_eq!(
            line_of_fire(at, at, None, &[]),
            LineOfFire::Clear { distance: 0.0 }
        );
    }

    /// An empty trace is treated as "no geometry available", not as "everything is solid".
    #[test]
    fn an_empty_world_trace_is_treated_as_absent() {
        let empty = WorldTrace::default();
        assert!(empty.is_empty());
        assert!(line_of_fire(Vec3::ZERO, Vec3::new(10.0, 0.0, 0.0), Some(&empty), &[]).is_clear());
    }

    /// `muzzle_world` composes in the original's own order: the local point goes through the BONE
    /// matrix first, then the body's world matrix. Composing them the other way round gives a
    /// different answer whenever either has a rotation, which is what this pins.
    #[test]
    fn the_muzzle_goes_through_the_bone_matrix_before_the_body_matrix() {
        let body_world = Mat4::from_translation(Vec3::new(100.0, 0.0, 0.0));
        let bone = Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2);
        let barrel = Vec3::new(1.0, 0.0, 0.0);

        // Bone first: (1,0,0) rotates to (0,1,0), then translates to (100,1,0).
        let muzzle = muzzle_world(body_world, bone, barrel);
        assert!(
            (muzzle - Vec3::new(100.0, 1.0, 0.0)).length() < 1e-5,
            "got {muzzle}"
        );

        // The wrong order would translate first and then rotate the whole 101 units around Z.
        let reversed = bone.transform_point3(body_world.transform_point3(barrel));
        assert!(
            (muzzle - reversed).length() > 1.0,
            "the two orders must not agree, or this test proves nothing"
        );
    }

    /// A muzzle offset of zero is just the bone's origin in world space -- the case every weapon
    /// whose `barrel` cell is `-` (parsed as `None` by `logic::items`) would degenerate to if a
    /// caller substituted a zero vector.
    #[test]
    fn a_zero_barrel_offset_is_the_bones_own_origin() {
        let body_world = Mat4::from_translation(Vec3::new(5.0, 6.0, 7.0));
        let bone = Mat4::from_translation(Vec3::new(0.0, 0.0, 1.5));
        let muzzle = muzzle_world(body_world, bone, Vec3::ZERO);
        assert!(
            (muzzle - Vec3::new(5.0, 6.0, 8.5)).length() < 1e-5,
            "got {muzzle}"
        );
    }
}
