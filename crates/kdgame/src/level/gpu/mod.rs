//! CPU draw preparation and the deliberately small base-texture wgpu renderer.
//!
//! File UVs already use a top-left origin, matching both the decoded texture row order and the GPU
//! convention, so neither [`GpuVertex`] preparation nor the WGSL flips V. See `prepare_draw` for
//! the corpus measurement behind that.

use super::assets::DecodedTexture;
use super::camera::{engine_matrix3_to_glam, Camera};
use super::grid_pass::{
    ContourStroke, GridLayerSetup, GridOverlayLayers, GridPass, GridPassSetup, SLOT_CONTOUR,
    SLOT_FRONT, SLOT_JOINT, SLOT_LAND, SLOT_PATH,
};
use super::halo::HaloInstance;
use super::halo_pass::{HaloPass, HaloPassSetup};
use super::particle_pass::{
    ParticleMaterialSetup, ParticlePass, ParticlePassSetup, ParticleSimulation,
};
use super::particles::{ParticleSprite, ParticleSystem};
use super::shader::{
    AlphaGen, BlendFactor, BlendMode, CullMode, MaterialState, RgbGen, TcModEntry,
};
use super::shadow_pass::{ShadowPass, ShadowPassSetup};
use super::skin_pass::{
    IdleInstanceSetup, SkinInstanceSetup, SkinKindSetup, SkinMaterialSetup, SkinPass,
    SkinPassSetup, StancePools,
};
use super::wave;
use super::winding::{vote_front_face_polarity, FrontFacePolarity};
use crate::logic::world_trace::WorldTrace;
use crate::model::pose::Clip;
use crate::model::skin_mesh::SkinMesh;
use crate::model::species::Action;
use crate::shell::assets::normalize_logical;
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use skin_ui::scene::GpuFrame;
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::sync::Arc;
use vis_mesh::geometry::Obb3;
use vis_mesh::RenderPiece;
use wgpu::util::DeviceExt;

mod create;
mod error;
mod geometry;
mod level;
mod materials;
mod pipelines;
mod prepared;
mod render;
mod resources;
mod state;
#[cfg(test)]
mod tests;
mod types;
mod uniforms;
mod validate;

pub use self::error::*;
pub use self::geometry::*;
pub use self::level::*;
pub use self::materials::*;
use self::pipelines::*;
pub use self::render::*;
use self::resources::*;
pub use self::state::*;
pub use self::types::*;
pub use self::uniforms::*;
pub use self::validate::*;

impl std::error::Error for GpuError {}
