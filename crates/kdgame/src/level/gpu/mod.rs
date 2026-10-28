//! Подготовка draw'ов на CPU и намеренно небольшой wgpu-рендерер базовых текстур.
//!
//! UV файла уже имеют начало слева сверху, что совпадает и с порядком строк декодированной текстуры, и с конвенцией GPU, поэтому ни подготовка [`GpuVertex`], ни WGSL V не переворачивают. Корпусный замер, на котором это держится, — в `prepare_draw`.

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
    AlphaGen, BlendFactor, BlendMode, CullMode, MaterialState, RgbGen, SecondUnitOp, StageUvSet,
    TcModEntry,
};
use super::shadow_pass::{silhouette_edge_for_quality, ShadowPass, ShadowPassSetup};
use super::skin_pass::{
    IdleInstanceSetup, SkinInstanceSetup, SkinKindSetup, SkinMaterialSetup, SkinPass,
    SkinPassSetup, StancePools,
};
use super::wave;
use super::winding::{vote_front_face_polarity, FrontFacePolarity};
use crate::data::normalize_logical;
use crate::logic::world_trace::WorldTrace;
use crate::model::pose::Clip;
use crate::model::skin_mesh::SkinMesh;
use crate::model::species::Action;
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use skin_ui::scene::GpuFrame;
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::sync::Arc;
use vis_mesh::geometry::Obb3;
use vis_mesh::RenderPiece;
use wgpu::util::DeviceExt;

mod cache;
mod create;
mod early;
mod error;
mod geometry;
mod level;
mod materials;
mod modern_fx;
pub mod modern_glass;
mod pipelines;
mod prepared;
mod rebuild;
mod render;
mod resources;
mod stage_uniforms;
mod state;
#[cfg(test)]
mod tests;
mod types;
mod uniforms;
mod validate;
mod warm;

use self::cache::CachedTexture;
#[cfg_attr(
    not(feature = "internals"),
    expect(unused_imports, reason = "шов тестов")
)]
pub use self::cache::{
    cached_texture_count, register as register_texture_cache, shared_object_build_count,
    texture_upload_count,
};
pub(in crate::level) use self::cache::{
    find as find_cached_texture, pipeline_cache, shared, skin_view,
};
use self::create::*;
pub(in crate::level) use self::early::offer as offer_early_upload;
pub use self::early::EarlyUploader;
pub use self::error::*;
pub use self::geometry::*;
pub use self::level::*;
pub use self::materials::*;
pub(in crate::level) use self::pipelines::overlay_pipeline;
use self::pipelines::*;
#[cfg_attr(
    not(feature = "internals"),
    expect(unused_imports, reason = "публичный путь для тестов и harness")
)]
pub use self::render::*;
use self::resources::*;
pub(in crate::level) use self::resources::{preload_shared_texture, texture_extra_mips};
use self::stage_uniforms::*;
pub use self::state::*;
pub use self::types::*;
pub use self::uniforms::*;
pub use self::validate::*;

impl std::error::Error for GpuError {}
