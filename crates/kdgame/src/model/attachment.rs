//! Where a held prop hangs off an animated body: `world = objWorld ∘ boneMatrix ∘ localPoint`.
//!
//! This is `Person`'s vtable slot 5 (`sub_444CB0`), the one the shooting code asks for a muzzle
//! point and the one a held `.SKIN` is drawn with. Three facts came off the disassembly and all
//! three are load-bearing:
//!
//! * **The bone is hardcoded to `"Bip01 R Hand"`** ([`HELD_ITEM_BONE`]). `sub_444CB0` passes that
//!   string literal to `sub_4557A0` (name -> bone index) and reads `boneRecord + 28` (the bone
//!   matrix) out of `sub_444E70`. `people.txt`'s `shot_bone` column is a COMMA LIST tokenised by
//!   `sub_42C2B0` into `HumanInfo+220` and is **not** what this slot uses; `view_bone` is the
//!   CAMERA anchor (`PersonBoneCameraStrategy`, `0x4B7C10`), also not this. The two-barrel
//!   alternation (`*(this+248) ^= 1`) is the VEHICLE counterpart `sub_444DC0`, not this one.
//! * **There is no extra rotation.** The local point is transformed by the bone matrix and then by
//!   the entity's world matrix at `this+404`, and that is the whole chain — no hand-offset quat,
//!   no per-weapon correction matrix.
//! * The order is `objWorld` LAST. `sub_4B6890` is a point transform, applied after the bone
//!   matrix, so composing matrices gives `objWorld * boneMatrix` in `glam`'s column-vector
//!   convention (`docs/m4-runtime-plan.md` §1).
//!
//! # Convention
//!
//! [`crate::model::pose::BonePose::matrix`] is already stored so that `matrix * point.extend(1.0)`
//! reproduces `sub_4567C0`'s row-vector arithmetic exactly (see that module's "Bone matrix
//! convention" section — the engine's rows become `glam` columns). Nothing here re-derives or
//! "fixes" that; it only composes with it, which is why every function below takes the object
//! world matrix as a plain [`Mat4`] and multiplies on the left.
//!
//! [`object_world`] builds that object matrix the same way `crate::level::skin_pass` already
//! places a body's skinned vertices (`world = rotation * local + position`, with `rotation =
//! Quat::from_rotation_z(facing_degrees.to_radians())`), so a prop and the hand holding it cannot
//! drift apart by using two different placements of the same body.

use glam::{Mat4, Quat, Vec3};

use super::pose::Pose;

/// The bone every held item and every muzzle point on a HUMAN hangs off, hardcoded in
/// `sub_444CB0` as a string literal. Matched case-insensitively downstream
/// ([`crate::model::pose::Pose::index_of`]), which the shipped corpus needs — bone-name
/// capitalization is not consistent across companion files.
pub const HELD_ITEM_BONE: &str = "Bip01 R Hand";

/// The entity world matrix (`sub_444CB0`'s `this+404`) for a body standing at `position` and
/// facing `facing_degrees` about `+Z`.
///
/// `facing_degrees` is the STORED facing ([`crate::logic::facing`]'s own invariant), and this
/// raw `RotZ(stored)` is exactly what the original builds: `sub_449660` hands the very scalar it
/// stores in `Person+0x170` to `sub_4B6840`, which writes `m11=cos m12=sin m21=-sin m22=cos` and
/// nothing else, and that matrix goes straight to `SetTransform(D3DTRANSFORMSTATE_WORLD)`. So no
/// `+-pi/2` belongs here, and the model's own local `-Y` is what ends up pointing forward.
///
/// Deliberately the SAME placement `crate::level::skin_pass::Instance` applies to its own skinned
/// vertices (`self.rotation * local + self.position`, `rotation =
/// Quat::from_rotation_z(facing_degrees.to_radians())`) rather than an independently derived one:
/// a held prop that used a different convention would slide off the hand for every body whose
/// facing is not zero, and the error would only show up on 11 of 12 clock-face headings.
#[must_use]
pub fn object_world(position: Vec3, facing_degrees: f32) -> Mat4 {
    Mat4::from_rotation_translation(Quat::from_rotation_z(facing_degrees.to_radians()), position)
}

/// `objWorld ∘ boneMatrix` for the bone named `bone_name` — the world transform to draw a mesh
/// whose vertices are authored in that bone's local space.
///
/// `None` when the pose has no such bone (`sub_4557A0` returning "not found"): the shipped corpus
/// really does have clips missing bones a companion `.SKIN` names (`women_army`, 4 of 633 clips —
/// `docs/m4-runtime-plan.md` §2), so this is a real branch, not a defensive one.
#[must_use]
pub fn bone_attachment(object_world: Mat4, pose: &Pose, bone_name: &str) -> Option<Mat4> {
    let index = pose.index_of(bone_name)?;
    Some(object_world * pose.bone(index).matrix())
}

/// [`bone_attachment`] on [`HELD_ITEM_BONE`] — the transform a held item's `.SKIN` is drawn with.
///
/// This is the call the renderer (M4 phase B) wants: build [`object_world`] from the body's
/// placement, sample its current [`Pose`], and the result is the model matrix of the prop.
#[must_use]
pub fn held_item_world(object_world: Mat4, pose: &Pose) -> Option<Mat4> {
    bone_attachment(object_world, pose, HELD_ITEM_BONE)
}

/// `sub_444CB0` itself: one point, given in the bone's local space, in world space.
///
/// Spelled out as the two transforms the original applies in order (bone matrix, then entity
/// world matrix) rather than as `bone_attachment(..).transform_point3(local)`, so the composition
/// order stays readable at the one place it is defined. Both spellings agree — the corresponding
/// test asserts it — but only this one matches the disassembly line for line.
#[must_use]
pub fn attached_point(
    object_world: Mat4,
    pose: &Pose,
    bone_name: &str,
    local: Vec3,
) -> Option<Vec3> {
    let index = pose.index_of(bone_name)?;
    let in_model_space = pose.bone(index).transform_point(local);
    Some(object_world.transform_point3(in_model_space))
}
