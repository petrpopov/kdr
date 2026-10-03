//! The GPU side of the level's whole population: several placed, animated bodies
//! (`crate::level::gpu::PlacedCharacterInstance`), each independently posed and cross-faded, drawn
//! against shared per-KIND GPU resources rather than per-body ones.
//!
//! Structurally this is still [`super::particle_pass`]'s shape -- the simulation (clip sampling,
//! skinning: [`crate::model::pose`]/[`crate::model::skin_mesh`]) knows nothing about wgpu, and this
//! module only turns its output into buffers -- extended in M4.6 for two things a single body never
//! needed:
//!
//! # Kind-level GPU resource sharing (`oracle/KNOWN_DIVERGENCES.md`'s M4.6 entry)
//!
//! Several bodies sharing a skin (`crate::level::gpu::CharacterKind`, deduplicated by
//! `crate::level::scene::load_population` on normalized skin path) share:
//! * the shader module, sampler and pipeline layout -- built ONCE per [`SkinPass`], not once per
//!   body or per kind;
//! * one [`wgpu::RenderPipeline`] per DISTINCT [`BlendMode`] across every kind's every piece (a
//!   [`Kind`]'s own material state, not a per-body property) -- [`Self::pipelines`];
//! * one bind group (texture + sampler + alpha-test uniform) and one index buffer per
//!   `(kind, piece)` -- [`KindPiece`] -- since neither depends on which body is being drawn.
//!
//! Only the deformed vertex buffer is genuinely per-body (`InstancePiece`): every body's own pose
//! moves its vertices differently, so this is the one thing that cannot be shared.
//!
//! # Per-body clip re-pick and cross-fade (`sub_44A000` / `sub_455510`)
//!
//! A body's [`crate::model::skin_mesh::BoneBinding`] is rebuilt every time its current clip
//! switches (not just once at creation, unlike M4.5's single always-looping clip): different clips
//! are not guaranteed to carry the same bone list (`crate::model::skin_mesh`'s own doc, the
//! `women_army` case), so a binding resolved against the outgoing clip's bone order would silently
//! misindex the incoming one.
//!
//! # Idle dispatch (`crate::logic::idle`)
//!
//! [`Instance`] no longer just spins one clip pool: it plays [`crate::model::species::Action::Stay`]
//! by default (species/*.txt's `SimpleStand`/`Freehands`/`Stay` cell -- typically ONE clip,
//! `f_st_stay_01`) and occasionally switches to `Action::Lazy`'s own pool (the SAME cell M4.6 used
//! exclusively) for a fidget, per `crate::logic::idle::dispatch`'s `Stay -> Lazy` roll -- see that
//! module's doc for the full state machine (`sub_443880`/`sub_448B40`/`sub_44AF50`), which this
//! module's [`Instance::update`] implements almost verbatim. [`IdleInstanceSetup::lazy_pool`] may be
//! empty (a species whose `Lazy` cell is blank in the data); [`Instance`] then never actually enters
//! `Lazy` (`Instance::resolved_next_action` falls back to `Stay`) rather than picking from nothing.
//!
//! Both pools share ONE [`crate::logic::rng::Lehmer`] stream per body (seeded from
//! [`super::gpu::PlacedCharacterInstance::rng_seed`]), for the very first clip, every roll, and
//! every variant re-pick within whichever pool is current (`sub_44A000`: `rand() % count`, no
//! weighting, no exclusion of the clip that just played) -- except the very first clip a body ever
//! plays, which cuts in with no blend at all (the original's own initialization passes a `0` blend
//! request). A finished clip's LAST sampled pose is frozen and cross-faded into the new clip's
//! freshly sampled pose over [`crate::model::pose::Clip::blend_duration`]
//! (`sub_455510`/`sub_4566E0`, `crate::logic::idle::requested_blend_seconds`'s `0.9`s for
//! `Lazy`/`Stay`). See [`Instance::update`].
//!
//! [`SkinPass::create`] (unchanged signature -- this crate's shadow/mutation test fixtures still
//! call it directly) builds every body with an empty `Lazy` pool, so those fixtures keep spinning a
//! single pool exactly as M4.6 left it, just now labeled `Stay`; the real population path
//! (`crate::level::gpu`) calls [`SkinPass::create_with_idle_pools`] instead, supplying each body's
//! real `Lazy` pool alongside its [`SkinInstanceSetup`].
//!
//! # Held item (M4 phase B, `sub_444CB0`)
//!
//! A body may also carry a prop in its right hand ([`IdleInstanceSetup::held_kind`]). The original
//! draws it as a separate mesh placed by `world = objWorld ∘ boneMatrix ∘ localPoint` off the
//! hardcoded bone `"Bip01 R Hand"` -- see [`crate::model::attachment`] for the disassembly and for
//! why there is no extra rotation in that chain. This module reproduces exactly that:
//!
//! * a prop's own geometry is built ONCE per kind, unposed, by
//!   [`crate::model::skin_mesh::SkinMesh::rest_positions`] ([`Kind::rest`]). That is not a
//!   shortcut: all 49 shipped weapon `.SKIN`s carry exactly one bone, named `Bip01 R Hand`, one
//!   influence per vertex, weight `1.0` -- measured, see that function's own doc -- so their
//!   vertices already live in the wielder's hand-bone space and there is nothing per-body to skin;
//! * per frame, the body's CURRENT pose (the same blended [`Pose`] its own vertices were deformed
//!   with, never a second sample) gives [`crate::model::attachment::held_item_world`], and the
//!   prop's vertices are transformed by that one matrix.
//!
//! The prop is drawn in the SAME pass, with the same pipelines/bind groups/index buffers as
//! bodies, immediately after the body that holds it, so a separate pass would only buy a second
//! set of pipelines and a second chance for the two to disagree about depth state.
//!
//! **A prop is USUALLY, not always, opaque geometry (M4-review correction).** Measured over all 31
//! shipped levels, the held props resolve to 149 `(kind, piece)` material slots: **147**
//! `BlendMode::Opaque`, **1** `Blend { SrcAlpha, InvSrcAlpha }` and **1**
//! `ModulateOpaqueFallback { DstColor, One }` -- both on the same prop, `energy`'s `mark21`
//! (`mark21shad`, which is also the single alpha-tested slot in the corpus, and `mark21gridshad`).
//! Those two pieces are drawn interleaved with opaque bodies under `depth_write_enabled: true`
//! with no back-to-front sort, which is not correct blending. It is also not a REGRESSION: BODY
//! pieces on the same maps already blend under exactly the same rule (measured: **139** of the
//! **1077** non-prop character `(kind, piece)` slots corpus-wide are non-`Opaque`), so ordering is
//! a pass-wide question, not something the held-prop decision
//! introduced.
//!
//! Because the whole prop moves as
//! one rigid piece, the transform is applied on the CPU into the same per-body staging vertex
//! buffer bodies already use, rather than through a new per-instance model-matrix uniform (which
//! would need its own bind-group layout, shader and pipeline set); the mesh, textures and index
//! buffers themselves are still shared per KIND, so a weapon carried by 20 bodies is loaded once.
//!
//! `held_item_world` is `None` for a body whose current clip has no `Bip01 R Hand` track at all,
//! and such a body simply does not draw its prop for that frame rather than drawing it at the
//! body's origin. **This branch is a guard, not an observed case (M4-review correction):** on the
//! shipped corpus it never fires -- of the 434 armed bodies across all 31 levels, every clip in
//! every body's `Stay` and `Lazy` pool carries a `Bip01 R Hand` track (measured: 0 without). The
//! `mor_*` (monster) clips are the only shipped ones that lack the bone, and nothing that carries
//! a weapon plays them, so the correct reading is "the port refuses to guess where an unbound prop
//! goes", not "some bodies drop their weapon".
//!
//! # Rotation about the world's `+Z` axis
//!
//! [`super::gpu::PlacedCharacterInstance::facing_degrees`] rotates the body's already-deformed,
//! model-space vertices about world `+Z` BEFORE translating by [`Instance::position`]
//! (`world = rotation * deformed_local + position`) -- exactly `sub_449660`'s own `RotZ(stored)`
//! world matrix, so this pass consumes the stored facing RAW and must keep doing so; see
//! [`crate::logic::facing`] for the invariant and that field's own doc for how the shipped
//! clock-hour reading gets there.
//!
//! # Only the base stage draws; no lighting, no vertex color; cull_mode: None
//!
//! Unchanged from M4.5 -- see `oracle/KNOWN_DIVERGENCES.md`'s M4.5 entry for the full reasoning
//! (no lightmap UV set exists on a `.SKIN` at all; `tcGen reflection` is out of scope; a normal/
//! vertex-color attribute does not exist post-skinning; no measured front-face convention exists
//! for deformed character geometry the way `winding.rs` established one for level geometry).

use super::assets::DecodedTexture;
use super::gpu::{blend_state, pipeline_blend, ScatteredItemDraw, ScatteredItemKind};
use super::shader::BlendMode;
use crate::logic::idle::{self, DispatchOutcome};
use crate::logic::rng::Lehmer;
use crate::model::attachment;
use crate::model::pose::{Clip, Pose, DEFAULT_ANISPEED};
use crate::model::skin_mesh::{BoneBinding, DeformedMesh, SkinMesh};
use crate::model::species::Action;
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Quat, Vec3};
use std::collections::HashMap;
use std::sync::Arc;
use wgpu::util::DeviceExt;

mod controls;
mod instance;
mod pass;
mod scatter;
mod setup;
#[cfg(test)]
mod tests;

use self::instance::*;
pub use self::pass::*;
pub use self::setup::*;
