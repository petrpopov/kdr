//! M4 phase A: the held-prop attachment math (`kdgame::model::attachment`, `sub_444CB0`).
//!
//! Composition order, the hardcoded `"Bip01 R Hand"` lookup, and the fact that there is no extra
//! rotation between the bone matrix and the entity world matrix. No shipped data is needed —
//! every case is a one-key synthetic clip, so these run everywhere.
//!
//! These live here rather than in a `#[cfg(test)] mod tests` inside `model/attachment.rs` only
//! because the lib's unit-test target was being edited concurrently while this was written; the
//! coverage is the same either way.

use glam::{Mat4, Quat, Vec3};
use kdgame::model::attachment::{
    attached_point, bone_attachment, held_item_world, object_world, HELD_ITEM_BONE,
};
use kdgame::model::pose::Clip;
use kdgame::model::skel::{Bone, PositionKey, RotationKey, Skel, Track};

/// A one-key clip whose bones sit at fixed transforms — enough to check composition order and the
/// bone lookup without touching the shipped corpus.
fn clip_with(bones: &[(&str, Vec3, Quat)]) -> Clip {
    let bones = bones
        .iter()
        .map(|(name, position, rotation)| Bone {
            name: (*name).to_owned(),
            track: Track {
                position: vec![PositionKey {
                    time: 0.0,
                    x: position.x,
                    y: position.y,
                    z: position.z,
                }],
                rotation: vec![RotationKey {
                    time: 0.0,
                    x: rotation.x,
                    y: rotation.y,
                    z: rotation.z,
                    w: rotation.w,
                }],
            },
        })
        .collect();
    Clip::from_skel(Skel {
        version: 0x8001,
        root: Track::default(),
        bones,
    })
}

#[test]
fn object_world_matches_the_skin_pass_placement_formula() {
    let position = Vec3::new(3.0, -4.0, 0.5);
    let facing = 90.0f32;
    let world = object_world(position, facing);
    // `level::skin_pass::Instance::update`'s literal `world = self.rotation * *position +
    // self.position`, which this matrix has to reproduce or a prop leaves the hand.
    let local = Vec3::new(1.0, 0.0, 0.0);
    let expected = Quat::from_rotation_z(facing.to_radians()) * local + position;
    assert!((world.transform_point3(local) - expected).length() < 1e-5);
}

#[test]
fn attachment_is_object_world_times_bone_matrix_with_no_extra_rotation() {
    let bone_position = Vec3::new(0.0, 0.0, 1.4);
    let bone_rotation = Quat::from_rotation_x(0.3);
    let clip = clip_with(&[(HELD_ITEM_BONE, bone_position, bone_rotation)]);
    let pose = clip.sample(0.0);
    let world = object_world(Vec3::new(2.0, 5.0, 0.0), 45.0);

    let attachment = held_item_world(world, &pose).expect("hand bone present");
    // `sub_444CB0` has NO extra local rotation: the product is exactly the two matrices.
    let expected = world * pose.bone(0).matrix();
    assert_eq!(attachment.to_cols_array(), expected.to_cols_array());

    // ... and the point form agrees with the matrix form for an off-origin local point (an extra
    // rotation between the two would show up here even where it cancels at the origin).
    let local = Vec3::new(0.11, -0.07, 0.23);
    let by_point = attached_point(world, &pose, HELD_ITEM_BONE, local).expect("hand bone");
    assert!((attachment.transform_point3(local) - by_point).length() < 1e-5);
}

#[test]
fn the_hand_bone_is_looked_up_by_name_case_insensitively() {
    // The shipped corpus mixes capitalization across companion files (`Pose::index_of`).
    let clip = clip_with(&[
        ("Bip01 Spine", Vec3::ZERO, Quat::IDENTITY),
        ("bip01 r hand", Vec3::new(0.4, 0.0, 1.2), Quat::IDENTITY),
    ]);
    let pose = clip.sample(0.0);
    let attachment =
        held_item_world(object_world(Vec3::ZERO, 0.0), &pose).expect("hand bone found");
    assert!(
        (attachment.transform_point3(Vec3::ZERO) - Vec3::new(0.4, 0.0, 1.2)).length() < 1e-6,
        "the SECOND bone is the hand -- picking bone 0 by position would fail here"
    );
}

#[test]
fn a_pose_without_the_hand_bone_resolves_to_nothing() {
    // `sub_4557A0` returning "not found" is a real branch: 4 of the 633 `women_army` clips are
    // missing bones their companion `.SKIN` names (`docs/m4-runtime-plan.md` §2).
    let clip = clip_with(&[("Bip01 Spine", Vec3::ZERO, Quat::IDENTITY)]);
    let pose = clip.sample(0.0);
    assert!(held_item_world(object_world(Vec3::ZERO, 0.0), &pose).is_none());
    assert!(attached_point(Mat4::IDENTITY, &pose, HELD_ITEM_BONE, Vec3::ZERO).is_none());
    // A bone that IS there still resolves through the generic entry point.
    assert!(bone_attachment(Mat4::IDENTITY, &pose, "Bip01 Spine").is_some());
}

#[test]
fn the_body_placement_is_applied_after_the_bone_matrix_not_before() {
    // Order matters: with a non-identity rotation on both sides the two orders disagree, and
    // swapping them is the single easiest way to get `objWorld o boneMatrix` wrong.
    let clip = clip_with(&[(HELD_ITEM_BONE, Vec3::new(0.0, 0.5, 1.0), Quat::IDENTITY)]);
    let pose = clip.sample(0.0);
    let world = object_world(Vec3::new(10.0, 0.0, 0.0), 90.0);
    let attachment = held_item_world(world, &pose).expect("hand bone present");
    let origin = attachment.transform_point3(Vec3::ZERO);
    // Body at (10,0,0) turned 90 deg about +Z: the hand's local +Y offset becomes world -X.
    assert!(
        (origin - Vec3::new(9.5, 0.0, 1.0)).length() < 1e-5,
        "{origin:?}"
    );
    let reversed = (pose.bone(0).matrix() * world).transform_point3(Vec3::ZERO);
    assert!(
        (origin - reversed).length() > 0.1,
        "the two multiplication orders must actually differ here, or this proves nothing"
    );
}
