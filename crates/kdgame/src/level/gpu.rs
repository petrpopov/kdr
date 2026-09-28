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

/// Блок D: сколько спрайтов на КАЖДЫЙ материал резервирует проход событийных эффектов.
///
/// Самая крупная шипнутая партикль-система взрыва даёт `MaxPartNum=50 * density + 10` = 60
/// частиц, но одним материалом рисуется не больше нескольких эффектов одновременно. 2048
/// спрайтов — это 12288 вершин по 36 байт = 442 КБ на материал, а материалов во всей таблице
/// `3DEffects.txt` ровно 7. ⭐ TD-E03: живых эффектов менеджер больше НЕ ограничивает (как и
/// оригинал), поэтому при насыщенной сцене этот пул — единственный ресурсный предел, и
/// переполнение обрезает ТОЛЬКО спрайты кадра (`ParticlePass::update`), не роняя ничего и не
/// трогая логическое время попадания/огня.
const EVENT_SPRITE_RESERVE: usize = 2048;

/// Dark navy background clear. Before this milestone the main pass wrote directly into an
/// `Rgba8UnormSrgb` target, so `wgpu::LoadOp::Clear`'s components were interpreted as LINEAR and
/// hardware-encoded to gamma on store; `7/11/19` there stored gamma bytes of roughly `46/59/77`
/// (`x -> 1.055*x^(1/2.4)-0.055` applied to `7/255` etc.). The main pass now writes directly into
/// gamma-encoded bytes ([`LEVEL_COLOR_FORMAT`] is non-sRGB, design doc's blending-space decision),
/// so the clear value IS the stored byte -- these are that same previously-implicit gamma byte
/// triple, spelled out explicitly, so the visible background does not shift as an unplanned side
/// effect of the format change.
const CLEAR_COLOR: wgpu::Color = wgpu::Color {
    r: 46.0 / 255.0,
    g: 59.0 / 255.0,
    b: 77.0 / 255.0,
    a: 1.0,
};

/// M8 block 9: the colour `HiddenMovementScreen`'s slot 15 clears the device with — `dwColor = 0`
/// (`sub_474CC0`, disassembled in `crate::logic::hidden_movement_screen`'s module doc). Black is
/// black in either encoding, so unlike [`CLEAR_COLOR`] this needs no gamma bookkeeping; the alpha
/// is `1.0` because this port presents the level frame OPAQUE
/// (`crates/kdgame/oracle/KNOWN_DIVERGENCES.md`, the M2 opaque-window entry).
const CURTAIN_COLOR: wgpu::Color = wgpu::Color {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 1.0,
};

/// The level's own fixed intermediate render-target format (design doc's blending-space decision):
/// non-sRGB, gamma-encoded colour throughout, matching the original's 8-bit D3D7 fixed-function
/// blending. Every main-pass pipeline targets this constant regardless of the caller's real surface
/// format (`frame.format`); [`GpuLevel::render`] resolves the difference with a final blit.
const LEVEL_COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// Interleaved geometry accepted by the opaque base-texture pipeline.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct GpuVertex {
    pub position: [f32; 3],
    pub uv: [f32; 2],
    /// The lightmap UV set. Zeroed when the source piece carries none.
    pub lm_uv: [f32; 2],
    /// Object-space vertex normal (M2.5 Task 6/§5), consumed only by `reflection.wgsl`'s
    /// `tcGen reflection` UV derivation -- every other pipeline ignores this attribute. Both
    /// `general/basis` (`basis.rs`'s `BasisVertex::normal`) and every shipped `MASCEV04` mesh piece
    /// carry one for 100% of their vertices (measured against the full 32-map corpus: 5750/5750
    /// shared-mesh pieces, 1574/1574 static-mesh pieces, no length mismatches), so the `[0, 0, 1]`
    /// fallback below is defensive rather than something the shipped corpus ever exercises.
    pub normal: [f32; 3],
}

/// Which floor a draw's geometry belongs to (M2.4).
///
/// `general/basis` tags every face with a floor index in its `+12` field (see `basis.rs`'s
/// `BasisFace::flags`; real range `{1, 2}` across all 32 shipped maps). Placed static objects and
/// shared-mesh instances carry no such tag at all -- the original loads them from a separate
/// per-floor `object` subtree it never reads a floor number back out of for drawing purposes --
/// so they get `Unassigned` here rather than a silent default floor, and always render regardless
/// of [`FloorVisibility`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Floor {
    /// A `general/basis` face's raw `+12` value, verbatim. Not a closed `{1, 2}` enum: modded data
    /// could ship a different value, and it still gets its own bucket and its own toggle-eligible
    /// draw rather than being folded into an existing floor.
    Numbered(u32),
    /// No floor tag (placed objects, shared-mesh instances, and the `transient/floors` fallback
    /// path taken when a level has no `general/basis` section at all).
    Unassigned,
    /// The level's skybox cube (M2.5 Chunk 2/M2.7 fix, `level/skybox.rs`): like [`Self::Unassigned`]
    /// it always renders and is never culled, but [`GpuLevel`] additionally re-centers it on the
    /// CURRENT camera position every frame (instead of the [`PreparedDraw::model`] baked once at
    /// prepare time) and never lets it write depth -- see [`GpuLevel::render`]'s per-frame model
    /// rewrite and [`pipeline_key_for_stage`]. Recon (`recon/MULTIPASS-AND-SKY.md` Q4, extended
    /// during this fix) confirms the six faces are not level-file data at all: `kdgame.exe`
    /// unconditionally constructs a `LongShot` member (`env/front|back|left|right|up|down`) inside
    /// every `PoLGameLevel`, so there was never a level-file section for the port to have missed --
    /// this variant's own camera-following behavior is this port's reconstruction of the "classic"
    /// distant-background convention, not a recovered original render path (bounded recon could not
    /// pin down the original's exact centering/extent/depth behavior; see
    /// `oracle/KNOWN_DIVERGENCES.md`).
    Sky,
}

/// Runtime floor visibility (M2.4 scope item 2): which [`Floor::Numbered`] draws
/// [`GpuLevel::render`] submits this frame. [`Floor::Unassigned`] draws always render. Cycled by a
/// key binding in the level scene (`crates/kdgame/src/level/scene.rs`); the port does not
/// reproduce the original's zoom-gated roof reveal (product decision,
/// `docs/superpowers/plans/2026-07-28-kdgame-m2.4-floors-and-roofs.md`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FloorVisibility {
    /// Every floor renders — what `Home` switches TO.
    All,
    /// Only the lowest-numbered floor tag present in the level renders, plus every
    /// [`Floor::Unassigned`] draw -- the original's "roof off" ground-floor reveal.
    ///
    /// ⭐ **The default, and a level really does open this way** (`PLAN.md` F6). The state lives in
    /// the global byte `byte_70C048`, which sits in the BSS tail of `.data` and is therefore zeroed
    /// by the PE loader; the level loader's tail (`sub_41EF70` at `0x41FD44`) only READS it, as
    /// `floor_limit = (byte != 0) + 1`. No initialiser exists anywhere — a whole-image scan for the
    /// literal finds six references and the only direct writer is `sub_420A40`, reachable solely
    /// from the `Home` key. So zero is the shipped starting state, and zero means ground floor
    /// only. See `docs/audit/recon-roof-initial-state.md`.
    ///
    /// ⚠️ Known divergence: in the original that byte is per-PROCESS and survives a level change,
    /// while this port rebuilds the scene per level and therefore resets to this default each time.
    #[default]
    GroundOnly,
}

/// What one [`PreparedStage`] samples: a named texture (indexes [`PreparedLevel::textures`]), or
/// the level's shared baked lightmap atlas (design doc §3 -- `$lightmap` is an ordinary stage, not
/// a bespoke pipeline). Every texture's GPU bind group carries the atlas view/sampler regardless
/// of which base texture it is, so a [`Self::Lightmap`] stage can reuse any valid texture index for
/// its bind group (`GpuLevel` picks the draw's own primary texture).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StageSource {
    Texture(usize),
    Lightmap,
}

/// One resolved, drawable stage of a [`PreparedDraw`] (M2.5 design doc §1-§4): everything
/// [`GpuLevel`] needs to key its per-stage pipeline and derive its per-stage uniform. Mirrors
/// [`crate::level::shader::RenderStage`] with its texture reference resolved to [`StageSource`]
/// and, for every stage after the first, `depth_write` already forced off (design doc §2's
/// multi-stage rule -- baked in at prepare time since it only needs this stage's position in the
/// list, which is fixed once, not a per-frame GPU decision).
#[derive(Clone, Debug, PartialEq)]
pub struct PreparedStage {
    pub source: StageSource,
    pub blend: BlendMode,
    pub uv_scale: [f32; 2],
    pub alpha_test: Option<f32>,
    pub depth_write: bool,
    pub depth_equal: bool,
    /// `clampmap` (clamp-to-edge) rather than `map` (repeat); design doc §4. Meaningless (and
    /// always `false`) for a [`StageSource::Lightmap`] stage, which always uses the atlas's own
    /// dedicated clamp sampler.
    pub clamp: bool,
    /// `tcGen reflection` (design doc §5, Task 6): this stage samples a view-space reflection UV
    /// (`reflection.wgsl`) instead of its stored vertex UV. Never `true` together with
    /// [`StageSource::Lightmap`] in the shipped corpus (`$lightmap` and `tcGen reflection` never
    /// co-occur in one stage, `SHADER-CORPUS-CENSUS.md` §4/§5) or with `clamp`.
    pub reflection: bool,
    /// `nomipmap` (M2.7 item 2): upload a single mip level for [`Self::source`]'s texture instead
    /// of a chain. Meaningless for a [`StageSource::Lightmap`] stage (the atlas is always a single
    /// level, no material drives it). When two stages of a level disagree on this for the SAME
    /// underlying texture (a shipped corpus rarity, if it occurs at all), `GpuLevel::create`
    /// resolves it by "any consumer says `nomipmap`" -- see its own texture-upload code.
    pub no_mipmap: bool,
    /// `rgbGen` (M2.6, recon `ANIMATION-AND-COLOR.md` Q1/Q2). [`RgbGen::Wave`] is evaluated on the
    /// CPU once per draw per frame ([`GpuLevel::render`]) into [`DrawUniform::color_multiplier`];
    /// [`RgbGen::Vertex`] renders identically to [`RgbGen::None`] (the `+24` `general/basis` field
    /// measurement did not support wiring it to a real per-vertex color -- see
    /// `oracle/KNOWN_DIVERGENCES.md`).
    pub rgb_gen: RgbGen,
    /// `alphaGen` (M2.6). See [`Self::rgb_gen`]'s doc comment.
    pub alpha_gen: AlphaGen,
    /// Dynamic `tcMod rotate`/`scroll` entries, in source order (M2.6, recon Q3). Composed into a
    /// texture transform matrix on the CPU once per draw per frame; empty (the identity transform)
    /// for a stage with no dynamic `tcMod` at all -- most stages.
    pub tcmod: Vec<TcModEntry>,
    /// `zbias`'s literal value, copied verbatim (M2.6, recon Q4). Joins [`PipelineKey`] as a depth-
    /// bias pipeline state; see [`depth_bias_for`] for the port's documented mapping decision.
    pub zbias: Option<i32>,
}

impl PreparedStage {
    /// Whether this stage's [`DrawUniform`] needs recomputing every frame from the current game
    /// clock (M2.6): a wave-driven `rgbGen`/`alphaGen`, or any dynamic `tcMod`. [`RgbGen::Vertex`]/
    /// [`AlphaGen::Vertex`] and `zbias` do NOT require a per-frame uniform rewrite (vertex color is
    /// static per-vertex GPU data were it wired up, and `zbias` is a pipeline-time depth-bias
    /// state, not a per-draw uniform).
    fn has_per_frame_animation(&self) -> bool {
        matches!(self.rgb_gen, RgbGen::Wave(_))
            || matches!(self.alpha_gen, AlphaGen::Wave(_))
            || !self.tcmod.is_empty()
    }
}

/// One resolved multipass stage input to [`PreparedLevel::from_multistage_pieces`]. Texture
/// resolution (turning a [`StageTexture::Map`] name into a real [`DecodedTexture`]) is the
/// caller's job, same as [`PreparedLevel::from_pieces`] already requires for its one stage.
pub struct StageInput<S: AsRef<str>> {
    pub texture: StageTextureInput<S>,
    pub blend: BlendMode,
    pub uv_scale: [f32; 2],
    pub alpha_test: Option<f32>,
    pub depth_write: bool,
    pub depth_equal: bool,
    pub clamp: bool,
    /// `tcGen reflection` (design doc §5, Task 6): see [`PreparedStage::reflection`].
    pub reflection: bool,
    /// `nomipmap` (M2.7 item 2): see [`PreparedStage::no_mipmap`].
    pub no_mipmap: bool,
    /// `rgbGen` (M2.6): see [`PreparedStage::rgb_gen`].
    pub rgb_gen: RgbGen,
    /// `alphaGen` (M2.6): see [`PreparedStage::alpha_gen`].
    pub alpha_gen: AlphaGen,
    /// Dynamic `tcMod` entries (M2.6): see [`PreparedStage::tcmod`].
    pub tcmod: Vec<TcModEntry>,
    /// `zbias` (M2.6): see [`PreparedStage::zbias`].
    pub zbias: Option<i32>,
}

/// The texture half of a [`StageInput`].
pub enum StageTextureInput<S: AsRef<str>> {
    Map { key: S, texture: DecodedTexture },
    Lightmap,
}

/// CPU-only draw packet: one material's worth of shared geometry, drawn once per
/// [`Self::stages`] entry (M2.5 multipass, design doc §2 -- "Do not duplicate geometry").
#[derive(Clone, Debug, PartialEq)]
pub struct PreparedDraw {
    pub name: String,
    pub vertices: Vec<GpuVertex>,
    /// Волна 3 (сток ВЗ): u32 — `general/basis` pd_5floor несёт 74272 вершины, u16-индекс
    /// такие карты не адресует; буфер индексов и `IndexFormat::Uint32` в рендере согласованы.
    pub indices: Vec<u32>,
    /// Legacy single-stage accessor: [`Self::stages`]`[0]`'s texture when that stage samples a
    /// named texture, otherwise an arbitrary valid index (see [`Self::stages`]'s doc comment for
    /// when that can happen). Kept for callers that only ever produced one stage (every
    /// [`PreparedLevel::from_pieces`] caller, pre-M2.5) and for [`GpuError`]/diagnostic reporting;
    /// [`GpuLevel::render`] itself draws from [`Self::stages`], not this field.
    pub texture: usize,
    /// Engine row-matrix transformed numerically into glam's column-matrix array.
    pub model: [f32; 16],
    /// Legacy single-stage accessor: [`Self::stages`]`[0]`'s own `uv_scale`.
    pub uv_scale: [f32; 2],
    /// The material-level state (M2.2): `cull`/`surfaceparam` flags, consumed by [`GpuLevel`] for
    /// every stage of this draw (design doc §1 -- `MaterialState` is not duplicated per stage).
    /// Its `blend`/`alpha_test`/`depth_*` fields mirror [`Self::stages`]`[0]` for a single-stage
    /// material (the M2/M2.2 selected-stage result); a multi-stage draw's actual per-stage
    /// blend/alpha/depth state lives in [`Self::stages`], not here.
    pub state: MaterialState,
    /// Mean of the piece's local-space (pre-`model`) vertex positions, computed once here.
    /// [`GpuLevel::render`] transforms it by `model` every frame to sort the transparent bucket
    /// back-to-front against the current camera position (design doc §6/Task B6).
    pub centroid: [f32; 3],
    /// Which floor this draw belongs to (M2.4), consumed by [`GpuLevel::render`] to filter draws
    /// by [`FloorVisibility`].
    pub floor: Floor,
    /// Every stage this draw executes, in source order, over the SAME [`Self::vertices`]/
    /// [`Self::indices`] (M2.5 design doc §1-§4). Always has at least one entry:
    /// [`PreparedLevel::from_pieces`] synthesizes a single entry from its one
    /// `(texture, uv_scale, MaterialState)` input;
    /// [`PreparedLevel::from_multistage_pieces`] builds the full list from a
    /// [`crate::level::shader::ShaderDef::stage_list`] result.
    pub stages: Vec<PreparedStage>,
    /// Whether [`Self::stages`] (always exactly one entry when this is `true`) is M2.1's folded
    /// base+lightmap fast path (design doc §3): `true` for every [`PreparedLevel::from_pieces`]
    /// draw (the untouched M2/M2.2 legacy single-stage model, which already renders through
    /// `lightmap.wgsl`'s two-stage multitexture fold whenever the level has an atlas), `false` for
    /// every [`PreparedLevel::from_multistage_pieces`] draw (the general per-stage path, where a
    /// `$lightmap` stage is drawn as its own ordinary blended pass instead). [`GpuLevel`] uses this
    /// to pick which compiled shader a draw's stage(s) render with.
    pub folds_lightmap: bool,
    /// This draw's own [`FrontFacePolarity`] (M2.7 item 1), majority-voted once here over the
    /// piece's own LOCAL-space triangles (`prepare_geometry`, before `model` is applied -- same
    /// space `SHADER-RENDER-STATE.md`'s winding measurement used). Meaningful only for
    /// [`Floor::Unassigned`] draws; [`effective_cull`]/[`effective_front_face`] ignore it for
    /// [`Floor::Numbered`]/[`Floor::Sky`], which have their own settled/don't-care conventions.
    /// Computed once per piece at prepare time (not per frame); recomputed once per placement
    /// instance of a shared-mesh asset rather than cached across placements -- a deliberate
    /// simplification, since every placement of the same shared-mesh asset carries byte-identical
    /// LOCAL-space geometry (`scene.rs`'s `project_placed_objects` only ever rewrites `piece.world`,
    /// never `positions`/`normals`/`indices`), so the vote is idempotent across placements and the
    /// whole shipped corpus (134774 object triangles) is cheap enough to vote over at prepare time
    /// without a cross-placement cache.
    pub polarity: FrontFacePolarity,
}

/// GPU-independent level data, safe to prepare before a device exists.
#[derive(Clone, Debug, PartialEq)]
pub struct PreparedLevel {
    /// Immutable draw packets. `Arc::make_mut` creates a new identity which invalidates an existing
    /// [`GpuLevel`] rather than allowing it to render stale buffers.
    pub draws: Arc<[PreparedDraw]>,
    /// Immutable decoded textures retained for lazy GPU creation.
    pub textures: Arc<[DecodedTexture]>,
    pub bounds: Obb3,
    /// Normalized texture identities parallel to `textures`; used for deterministic deduplication.
    pub texture_keys: Arc<[String]>,
    /// The level's baked lightmap atlas. `None` selects the base-only pipeline, which is byte
    /// identical to M2: a map with no atlas, a disabled `system.video.lightmaps`, or geometry with
    /// no second UV set all land here.
    pub lightmap: Option<Arc<DecodedTexture>>,
    /// The level's placed halo sprites (`recon/HALO-EFFECTS.md`), empty when the map places none
    /// or the effect table could not be read. Unlike every other field here these are NOT draw
    /// packets: halos are rebuilt each frame by [`super::halo_pass::HaloPass`], so what is stored
    /// is their placement data, not geometry.
    pub halos: Arc<[HaloInstance]>,
    /// The `halo` material resolved out of `Shaders.sys/effects.shader`: the sprite texture and
    /// the blend its `blendfunc` asks for. `None` whenever [`Self::halos`] is empty.
    pub halo_material: Option<Arc<HaloMaterial>>,
    /// The level's placed particle systems (`crate::level::particles`), empty when the map places
    /// none. Like [`Self::halos`] these are not draw packets but live simulations: the renderer
    /// advances each one and rebuilds its sprites every frame.
    ///
    /// Unlike halos, particles do NOT all share one material: the five shipped systems name five
    /// different ones, so each system carries an index into [`Self::particle_materials`].
    pub particles: Arc<[PlacedParticles]>,
    /// The materials [`Self::particles`] index into, deduplicated by name. Empty whenever
    /// [`Self::particles`] is.
    pub particle_materials: Arc<[ParticleMaterial]>,
    /// M4.6: every distinct skin+material set the level's population needs, deduplicated so that
    /// several bodies sharing one `.SKIN` (or a `.SKIN` whose own pieces reuse one texture --
    /// `hacker_head_shad`/`hacker_eye_shad` both sampling `head.tga`) share ONE mesh/material set
    /// instead of each body carrying its own copy (`oracle/KNOWN_DIVERGENCES.md`'s M4.6 entry).
    /// [`Self::characters`] indexes into this. Empty when the level places nobody, or nobody's
    /// data resolved -- tolerated exactly like a missing halo or particle system.
    pub character_kinds: Arc<[CharacterKind]>,
    /// M4.6: every placed, animated body the level's population resolved
    /// (`crate::logic::spawn_runtime::populate`, see `crate::level::scene::load_population`).
    /// Empty under the same conditions as [`Self::character_kinds`].
    pub characters: Arc<[PlacedCharacterInstance]>,
    /// The `person_simple_shadow` material (`Shaders.sys/shaders.shader`) every placed character's
    /// shadow draws with (`level/shadow_pass.rs`). Like [`Self::halo_material`], `None` whenever
    /// there is nothing to attach it to (an empty [`Self::characters`]) or the material/texture did
    /// not resolve -- a level then renders its population with no shadows rather than failing to
    /// load.
    pub shadow_material: Option<Arc<ShadowMaterial>>,
    /// M5.3: the level's four tactical hex overlay materials (`level/grid_pass.rs`). Engine-wide
    /// content (`Shaders.sys/effects.shader`), not level-placed, so unlike [`Self::halo_material`]
    /// this is never empty for a level that loaded at all -- but any INDIVIDUAL layer inside it can
    /// still be `None` if that one material or texture failed to resolve.
    pub grid_materials: Arc<GridMaterials>,
    /// Блок D: материалы, которыми рисуются СОБЫТИЙНЫЕ эффекты (`level/effects.rs`) — выстрел,
    /// попадание, взрыв, горящая земля.
    ///
    /// Отдельный список, а не расширение [`Self::particle_materials`], по двум причинам. Во-первых,
    /// там лежат материалы того, что уровень РАЗМЕСТИЛ, и корпусный тест проверяет этот список
    /// именно как «что разместила карта». Во-вторых, эти материалы — движковое содержимое: их
    /// разрешают один раз по всей таблице `3DEffects.txt` (во всём шипнутом файле их ровно 7 на
    /// 25 систем), независимо от того, что стоит на карте. Пусто, когда таблицы эффектов нет.
    pub event_particle_materials: Arc<[ParticleMaterial]>,
}

/// The shipped `halo` material, reduced to what the halo pass needs.
#[derive(Debug, Clone, PartialEq)]
pub struct HaloMaterial {
    pub texture: DecodedTexture,
    pub blend: BlendMode,
}

/// One of the four tactical hex overlay materials (M5.3): `joint_grid`/`path_grid`/`land_grid`/
/// `front_grid`, all defined in the SAME `Shaders.sys/effects.shader` as [`HaloMaterial`] and
/// [`ParticleMaterial`] (`level/grid_pass.rs`'s own module doc). Every shipped one is `blendfunc
/// blend` with no `rgbGen`, so `blend` is the only field this reduces to.
#[derive(Debug, Clone, PartialEq)]
pub struct GridLayerMaterial {
    pub texture: DecodedTexture,
    pub blend: BlendMode,
}

/// A level's whole tactical hex overlay material set (M5.3) -- one slot per layer, `None` when
/// that layer's material or texture did not resolve (the level still renders, just without that
/// one layer, the same tolerant contract [`HaloMaterial`]/[`ParticleMaterial`] already have).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GridMaterials {
    pub path: Option<GridLayerMaterial>,
    pub front: Option<GridLayerMaterial>,
    pub joint: Option<GridLayerMaterial>,
    pub land: Option<GridLayerMaterial>,
    /// ⭐ KDR-147/TD-H03: `purewhite` (`shaders.sys/shaders.shader`, НЕ effects.shader) —
    /// белые контуры зон видимости `sub_443FA0`. Отдельный слот того же пасса меток.
    pub contour: Option<GridLayerMaterial>,
}

impl GridMaterials {
    #[must_use]
    fn is_empty(&self) -> bool {
        self.path.is_none()
            && self.front.is_none()
            && self.joint.is_none()
            && self.land.is_none()
            && self.contour.is_none()
    }

    /// The four layers in [`super::grid_pass`]'s own SLOT order (`SLOT_PATH`, `SLOT_FRONT`,
    /// `SLOT_JOINT`, `SLOT_LAND`), paired with each layer's shader name -- the ONE place slot-index
    /// <-> field correspondence is written down for the MATERIAL side, mirroring
    /// [`GridOverlayLayers::slots`] on the content side. `GpuLevel::create` goes through this
    /// instead of hand-writing `layers[SLOT_PATH] = ...; layers[SLOT_FRONT] = ...` four times --
    /// review found that repetition (this method, `GpuLevel::create`'s old body, and
    /// `GridPass::update`'s own array literal) was three UNENFORCED copies of the same mapping,
    /// where transposing two lines in any one of them would silently draw `front`'s texture on
    /// `path`'s hexes with no test failing.
    fn slots(&self) -> [(&Option<GridLayerMaterial>, &'static str); 4] {
        let mut slots: [(&Option<GridLayerMaterial>, &'static str); 4] = [
            (&self.path, "path_grid"),
            (&self.path, "path_grid"),
            (&self.path, "path_grid"),
            (&self.path, "path_grid"),
        ];
        slots[SLOT_PATH] = (&self.path, "path_grid");
        slots[SLOT_FRONT] = (&self.front, "front_grid");
        slots[SLOT_JOINT] = (&self.joint, "joint_grid");
        slots[SLOT_LAND] = (&self.land, "land_grid");
        slots
    }
}

/// The shipped `person_complex_shadow` material (`level/shadow_pass.rs`'s own module doc), reduced
/// to what [`super::shadow_pass::ShadowPass`] needs -- which is only its blend state: the shipped
/// stage's own map is the placeholder `_absent_`, and `ComplexShadow` rasterizes each body's
/// silhouette texture itself every rebuild rather than sampling a shipped sprite.
#[derive(Debug, Clone, PartialEq)]
pub struct ShadowMaterial {
    pub blend: BlendMode,
    /// `system.video.shadowrate` (`crate::core::config::VideoConfig::shadow_rate`), carried here
    /// rather than as a separate [`PreparedLevel`] field since it is only ever consumed alongside
    /// this material, by the one pass this material is for.
    pub shadow_rate: f32,
}

/// One placed particle system and the material its sprites draw with.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedParticles {
    /// The system's own name in `3DEffects.txt` (`small_flame`, `firefly`, ...), carried for
    /// diagnostics and capture output; the simulation itself does not need it.
    pub system_name: String,
    pub system: ParticleSystem,
    /// Index into [`PreparedLevel::particle_materials`], validated by
    /// [`PreparedLevel::validate`].
    pub material: usize,
}

/// One particle material out of `Shaders.sys/effects.shader`, reduced to what a sprite pass needs.
///
/// The five shipped ones differ in all three fields, so none of them may be assumed: `fire` is
/// `src_alpha one` over `rgbGen vertex`, `fire_fly` is `add`, `heavy_smoke`/`vapour` are ordinary
/// `blend` with `alphaGen vertex`, and `smoke` adds `alphafunc gt0` on top of that.
#[derive(Debug, Clone, PartialEq)]
pub struct ParticleMaterial {
    /// The material's name in the shader file, so the renderer can key its pipelines by something
    /// stable and a diagnostic can say which material it means.
    pub name: String,
    pub texture: DecodedTexture,
    pub blend: BlendMode,
    /// `alphaFunc`'s discard threshold, in the same "keep when `alpha > threshold`" form
    /// [`MaterialState::alpha_test`] uses. Only `smoke` ships one.
    pub alpha_test: Option<f32>,
}

/// One `.SKIN` piece's material, reduced to what [`super::skin_pass::SkinPass`] needs: the base
/// stage only (`ShaderDef::base_material`/`material_state`, resolved against
/// `Shaders.sys/units.shader`) -- this milestone deliberately does not draw a `$lightmap` stage
/// for a character (it has no lightmap UVs and the level atlas would be the wrong light anyway)
/// or a `tcGen reflection` stage (`hacker_glass_shad`'s glass panel); see
/// `oracle/KNOWN_DIVERGENCES.md`.
#[derive(Debug, Clone, PartialEq)]
pub struct SkinPieceMaterial {
    /// Index into [`PreparedLevel::textures`] -- the SAME deduplicated pool the level's own draws
    /// index into (`PreparedLevel::with_characters`'s doc), not an owned copy: several bodies
    /// sharing a [`CharacterKind`], or a skin whose own pieces reuse one texture file, never hold
    /// more than one copy of that texture's bytes **on the CPU**.
    ///
    /// **That is a statement about host memory only (M4-review correction).** On the GPU,
    /// `super::skin_pass::KindPiece::create` calls `create_texture` + `write_texture` once per
    /// `(kind, piece)` pair, so two pieces resolving to the SAME index here still upload two
    /// copies. Today that costs nothing measurable -- on every one of the 31 shipped levels the
    /// held-prop `(kind, piece)` pairs map to exactly as many DISTINCT texture indices as there
    /// are pairs (149 pairs corpus-wide, no level with a repeat) -- but that is a property of the
    /// shipped data, not of this design, and a skin whose pieces shared one texture would pay for
    /// it twice.
    pub texture: usize,
    pub blend: BlendMode,
    /// `alphaFunc`'s discard threshold, same convention as [`ParticleMaterial::alpha_test`].
    pub alpha_test: Option<f32>,
}

/// One distinct skin+material set the level's population needs (M4.6). Several
/// [`PlacedCharacterInstance`]s index into the SAME [`CharacterKind`] when they share a skin
/// (`crate::level::scene::load_population` deduplicates by normalized skin path), which is what
/// lets [`GpuLevel`] build one pipeline/bind-group/index-buffer per KIND rather than per body --
/// see `oracle/KNOWN_DIVERGENCES.md`'s M4.6 entry.
///
/// Unlike [`PreparedDraw`] this is not pre-tessellated geometry: [`Self::mesh`]'s vertex
/// positions are an accumulator ([`SkinMesh`]'s own doc), rebuilt every frame by
/// [`super::skin_pass::SkinPass`] from whichever clip a given instance is currently playing. So
/// this struct carries the INPUTS to that per-frame deformation, not its output.
#[derive(Clone, Debug, PartialEq)]
pub struct CharacterKind {
    pub mesh: Arc<SkinMesh>,
    /// Parallel to `mesh.pieces()`, same order and length ([`PreparedLevel::validate`] checks
    /// this).
    pub materials: Vec<SkinPieceMaterial>,
}

/// ⭐ KDR-100: материал одного куска скина ЛЕЖАЩЕГО ПРЕДМЕТА — то же, что
/// [`SkinPieceMaterial`], но текстура несёт СВОИ байты (`Arc`), а не индекс в пуле уровня:
/// скины предметов заводятся лениво, во время игры (дроп с трупа), в неизменяемый слепок
/// [`PreparedLevel`] их не положить.
#[derive(Clone, Debug)]
pub struct ScatteredItemMaterial {
    /// Имя материала куска — только для подписи GPU-объектов и диагностики.
    pub name: String,
    pub texture: Arc<DecodedTexture>,
    pub blend: BlendMode,
    pub alpha_test: Option<f32>,
}

/// ⭐ KDR-100: один вид лежащего предмета — скин `Animations/skins/items/<item_model>.skin`
/// (`[ДИЗ 0x40F350]`: ScatteredItem::ctor грузит его тем же загрузчиком `sub_43BF40`, что и
/// проп в руке; скелет `Animations/anims/items/item.skel` общий, промах — fallback
/// `What_is.skin`). Предметы на shipped-скинах однотонные, так что геометрия — rest-позиции
/// меша под одной матрицей, ровно как у пропа в руке; отдельного скиннинга нет.
#[derive(Clone)]
pub struct ScatteredItemKind {
    /// Ключ дедупликации — разрешённый логический путь скина в нижнем регистре.
    pub key: String,
    pub mesh: Arc<SkinMesh>,
    /// Parallel to `mesh.pieces()`, same order and length.
    pub materials: Vec<ScatteredItemMaterial>,
}

impl PartialEq for ScatteredItemKind {
    /// По ключу: одна и та же цель — не перестраивать GPU-ресурсы дважды.
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl std::fmt::Debug for ScatteredItemKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScatteredItemKind")
            .field("key", &self.key)
            .field("pieces", &self.mesh.pieces().len())
            .finish_non_exhaustive()
    }
}

/// ⭐ KDR-100: ОДНА нарисованная модель лежащего предмета этого кадра — точная копия
/// оригинального `ScatteredItem` (`+0x08..+0x18`, `[ДИЗ 0x40F350..0x40F632]`): позиция
/// (z посажен на «пол + 0.1»), случайный поворот `rand01()*100` и случайный масштаб
/// `1.0 + rand01()` (оба броска — ГПСЧ сцены при первом рисовании предмета; у оригинала
/// те же формулы на `rand()` CRT, значения расходятся бросок в бросок — `KNOWN_DIVERGENCES`).
/// Смысл полей `+0x14`/`+0x18` («поворот», «масштаб») — [ВЫВ] разведки: формулы сняты
/// дизассемблером, но потребитель полей не найден (UNRESOLVED аудита); других float-полей
/// у `ScatteredItem` нет.
#[derive(Clone, Debug, PartialEq)]
pub struct ScatteredItemDraw {
    /// Ключ вида ([`ScatteredItemKind::key`]); вид, которого в кадре нет, рисуется первым
    /// появившимся (сцена разрешает ключи в виды до пуша).
    pub kind: String,
    pub position: [f32; 3],
    pub rotation_degrees: f32,
    /// ⭐ KDR-146: наклон летящего обломка вокруг мировой Y (тангаж) и мировой X (крен),
    /// градусы — как [`Self::rotation_degrees`]. Лежащие предметы несут нули и рисуются
    /// прежней матрицей `T·Rz·S`; обломок в полёте кувыркается по всем трём осям
    /// (`T·Rz·Ry·Rx·S`, [`super::skin_pass::SkinPass::set_scattered_items`]).
    pub tilt_y_degrees: f32,
    pub tilt_x_degrees: f32,
    pub scale: f32,
}

/// One placed, animated body (M4.6): one entry of `crate::logic::spawn_runtime::populate`'s
/// result, resolved to a drawable skin/clip-pool by `crate::level::scene::load_population`.
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedCharacterInstance {
    /// Index into [`PreparedLevel::character_kinds`].
    pub kind: usize,
    /// This body's `(SimpleStand, Freehands, Stay)` cell -- the default idle action (M4.9,
    /// `crate::level::skin_pass`'s module doc's "Idle dispatch" section). One clip is picked
    /// uniformly at random when the body is created, and again every time the currently-playing
    /// one finishes (`sub_44A000`) -- never empty: [`PreparedLevel::validate`] rejects an instance
    /// with nothing to play (`crate::level::scene::load_population` falls back to
    /// [`Self::lazy_clip_pool`] first, when a species' own `Stay` cell is blank in the data).
    pub clip_pool: Arc<[Arc<Clip>]>,
    /// This body's `(SimpleStand, Freehands, Lazy)` cell -- the occasional fidget
    /// `crate::logic::idle::dispatch`'s `Stay -> Lazy` roll switches into. May be empty (a species
    /// whose `Lazy` cell is blank in the data); unlike [`Self::clip_pool`] this is never validated
    /// non-empty, since a body that never fidgets is still a fully playable body.
    pub lazy_clip_pool: Arc<[Arc<Clip>]>,
    /// M5.5c: this body's `(SimpleStand, class, Walk)` cell -- what a live walker (`crate::level::
    /// scene::GameScene`'s `ActiveMovement`) switches into while this body is actually walking a
    /// route (`crate::level::skin_pass::Instance::request_action`). May be empty, same "never
    /// silently invented, just never entered" contract as [`Self::lazy_clip_pool`] -- see
    /// `crate::level::skin_pass::IdleInstanceSetup::walk_pool`'s own doc for why an empty pool here
    /// never actually reaches a walking body in practice (`crate::level::scene::load_population`
    /// refuses to start a walk without a non-empty one).
    pub walk_clip_pool: Arc<[Arc<Clip>]>,
    /// M5.8: this body's `(SimpleStand, class, Run)` cell -- the row a walker plays instead of
    /// [`Self::walk_clip_pool`] while its own `crate::level::scene::PopulationPlacement::gait` is
    /// `crate::logic::movepoints::Gait::Run`. Frequently empty (10 of the 37 shipped species carry
    /// no `Run` clips at all, and `Autocannon`/`Rocket` columns are blank in almost every species
    /// that does); a body whose pool is empty simply can never be put into `Gait::Run` at all
    /// (`crate::logic::movepoints::can_run`), so this pool being empty and the body running are
    /// mutually exclusive by construction, not by luck.
    pub run_clip_pool: Arc<[Arc<Clip>]>,
    /// M5.5c: this body's `(SimpleStand, class, Turn)` cell -- what the same live walker switches
    /// into while turning in place before its first step. May be empty, same fallback-to-`Stay`
    /// contract as [`Self::walk_clip_pool`].
    pub turn_clip_pool: Arc<[Arc<Clip>]>,
    /// M13 (P1-16): this body's `(SimpleStand, class, Shoot)` cell -- the row `ShootActivity` plays
    /// as the weapon comes up (anim code `12`). Same fallback-to-`Stay` contract as
    /// [`Self::walk_clip_pool`].
    pub shoot_clip_pool: Arc<[Arc<Clip>]>,
    /// M13 (P1-16): this body's `(SimpleStand, class, Shoot Recoil)` cell -- **the shot**, anim code
    /// `13`, once per bullet. Nothing in the port asked for it before M13, which is exactly why a
    /// firing body did not move on screen.
    pub shoot_recoil_clip_pool: Arc<[Arc<Clip>]>,
    /// ⭐ Ранения: this body's `(stance, class, Hurt)` cell -- the row the damager
    /// (`sub_584D60`) orders OVER the body's current motion when a bullet lands and the body
    /// survives (anim code `4`, the "фигурка качается" clip). May be empty -- the same "may be
    /// blank, falls back to Stay" contract as every pool above; crouched blocks of the shipped
    /// species carry `-`.
    pub hurt_clip_pool: Arc<[Arc<Clip>]>,
    /// ⭐ Тяжёлое ранение: `(stance, class, Fall)` cell -- anim code `7`, the same damager's
    /// answer when the physical-slot damage total exceeds 40 (`damage::hit_reaction`). May be
    /// empty, like its neighbour.
    pub fall_clip_pool: Arc<[Arc<Clip>]>,
    /// KDR-41: this body's `(stance, class, Death)` cell -- the row the death strategy plays as
    /// the body's last animation order (anim code `3`, `crate::logic::shoot_activity::ANIM_DEATH`).
    /// May be empty -- the same "may be blank, falls back to Stay" contract as every pool above;
    /// `oracle/KNOWN_DIVERGENCES.md` records what the fallback means for a corpse.
    pub death_clip_pool: Arc<[Arc<Clip>]>,
    /// World-space placement, copied verbatim from `Grid::hexes[hex].center`.
    pub position: [f32; 3],
    /// World-space rotation about the world's `+Z` axis, in DEGREES -- the body's STORED facing
    /// ([`crate::logic::facing`]'s own invariant, `sub_449660`: the world matrix is literally
    /// `RotZ(stored)`, which is what this field feeds), copied verbatim from
    /// `crate::logic::spawn_runtime::PlacedCharacter::facing_degrees` -- the shipped `direction`
    /// cell's clock hour was converted back at TOKENIZE time, where the original converts it
    /// (`sub_54A140`'s `-(h + 6) * 30`, disassembled -- NOT the "hour times 30" this port assumed
    /// until `docs/bugs/2026-08-04-walking-sideways.md`). The direction the body LOOKS is
    /// [`crate::logic::facing::forward`] of this angle, a quarter turn away from it; nothing that
    /// derives a direction from this field may open-code that quarter turn.
    pub facing_degrees: f32,
    /// Deterministic per-body seed for [`Self::clip_pool`]'s re-picks (`crate::logic::rng::Lehmer`)
    /// -- drawn once, at population time, from the SAME stream that placed this body, so a
    /// capture/test reproduces which clip plays without needing to replay the whole spawn RNG
    /// sequence.
    pub rng_seed: u32,
    /// Index into [`PreparedLevel::character_kinds`] naming the prop this body holds in its right
    /// hand (M4 phase B) -- `crate::logic::hold::held_item`'s `skin_logical`, resolved through the
    /// SAME `resolve_character_kind` path (and therefore the same dedup) a body skin takes, which
    /// is why it indexes the same list and needs the same offsetting in
    /// [`PreparedLevel::with_characters`]/[`PreparedLevel::merge`].
    ///
    /// `None` for empty hands, for a `hands` cell nothing resolves, and for every `tech.txt` body.
    /// That last one is a DECISION of `crate::level::scene::resolve_vehicle_body`, not a property
    /// of the data: a `PlacedCharacter` carries all seven equipment slots whatever section placed
    /// it, so a spawn row can arm a vehicle even though `tech.txt` has no `hold_type`/`hold_model`
    /// columns to draw one from. No shipped row does (measured: 0 of 194 tech bodies across the 31
    /// shipped tables carry anything in any slot), and one that did is now diagnosed rather than
    /// silently ignored (`scene::ignored_vehicle_item_slots`).
    pub held_kind: Option<usize>,
}

/// One [`CharacterKind`] piece's material, before texture dedup -- the caller-supplied input
/// [`PreparedLevel::with_characters`] folds into the shared texture pool. Mirrors the
/// `(texture_key, DecodedTexture, ..)` shape [`PreparedLevel::from_pieces`] already accepts for
/// level geometry.
pub struct CharacterKindMaterialInput {
    /// Raw (not yet normalized) logical texture path, as read off `Shaders.sys/units.shader`.
    pub texture_key: String,
    pub texture: DecodedTexture,
    pub blend: BlendMode,
    pub alpha_test: Option<f32>,
}

/// One [`CharacterKind`] before texture dedup -- see [`PreparedLevel::with_characters`].
pub struct CharacterKindInput {
    pub mesh: Arc<SkinMesh>,
    /// Parallel to `mesh.pieces()`.
    pub materials: Vec<CharacterKindMaterialInput>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GpuError {
    InvalidIndexCount {
        piece: String,
        count: usize,
    },
    IndexOutOfRange {
        piece: String,
        index: u32,
        vertices: usize,
    },
    IndexCountTooLarge {
        piece: String,
        count: usize,
    },
    NonFiniteVertex {
        piece: String,
        vertex: usize,
    },
    NonFiniteTransform {
        piece: String,
    },
    NonFiniteUvScale {
        piece: String,
    },
    NonFiniteBounds,
    InvalidTexture {
        key: String,
        width: u32,
        height: u32,
        rgba_len: usize,
    },
    /// A [`DecodedTexture::shipped_mips`] entry's dimensions do not form the standard "halve, floor
    /// at 1" mip pyramid its position in the chain requires (review finding: `validate_texture`
    /// previously only checked each mip's byte length against ITS OWN claimed dimensions, never
    /// that those dimensions were consistent with level 0's -- so a hand-built [`DecodedTexture`]
    /// (a public type with public fields) carrying e.g. a 3x3 mip under a 4x4 base would panic
    /// inside `wgpu::Queue::write_texture` instead of being rejected here).
    InvalidMipChain {
        key: String,
        level: usize,
        width: u32,
        height: u32,
        expected_width: u32,
        expected_height: u32,
    },
    TextureReference {
        draw: String,
        texture: usize,
        textures: usize,
    },
    /// A [`PlacedParticles`] names a material with no entry in
    /// [`PreparedLevel::particle_materials`].
    ParticleMaterialReference {
        system: String,
        material: usize,
        materials: usize,
    },
    /// A [`PreparedDraw`]'s stage list resolved to zero renderable stages -- design doc §2 requires
    /// at least one, since a draw with none has nothing for [`GpuLevel::render`] to do.
    NoTextureStage {
        piece: String,
    },
    /// A [`CharacterKind`]'s material list is not parallel to its mesh's piece list -- every
    /// caller (`crate::level::scene::load_population`) builds one material per `mesh.pieces()`
    /// entry, so a mismatch here means a [`PreparedLevel::merge`]/struct-update assembled a
    /// kind against a mesh it does not belong to.
    CharacterKindMaterialCount {
        kind: usize,
        pieces: usize,
        materials: usize,
    },
    /// A [`CharacterKind`]'s material names a texture index with nothing behind it in
    /// [`PreparedLevel::textures`].
    CharacterTextureReference {
        kind: usize,
        texture: usize,
        textures: usize,
    },
    /// A [`PlacedCharacterInstance`] names a [`CharacterKind`] index with nothing behind it in
    /// [`PreparedLevel::character_kinds`].
    CharacterKindReference {
        character: usize,
        kind: usize,
        kinds: usize,
    },
    /// A [`PlacedCharacterInstance`] carries an empty clip pool -- there would be nothing for
    /// `crate::level::skin_pass::SkinPass` to pick a clip from at all.
    EmptyClipPool {
        character: usize,
    },
    ResourceMismatch,
    /// A draw's cache key has no entry in [`GpuLevel::pipelines`] at render time. The invariant
    /// this guards ("a pipeline was built for every draw's key at create/format-change time") holds
    /// for every path in this module today; this is a defensive error rather than a panic because
    /// the crate is data-path panic-free.
    MissingPipeline {
        draw: String,
    },
    ZeroTargetSize,
    ArithmeticOverflow {
        resource: &'static str,
    },
    LimitExceeded {
        resource: &'static str,
        value: u64,
        limit: u64,
    },
}

impl fmt::Display for GpuError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidIndexCount { piece, count } => {
                write!(f, "piece {piece:?} has non-triangle index count {count}")
            }
            Self::IndexOutOfRange {
                piece,
                index,
                vertices,
            } => write!(
                f,
                "piece {piece:?} index {index} exceeds {vertices} vertices"
            ),
            Self::IndexCountTooLarge { piece, count } => write!(
                f,
                "piece {piece:?} has {count} indices, exceeding GPU range"
            ),
            Self::NonFiniteVertex { piece, vertex } => {
                write!(f, "piece {piece:?} vertex {vertex} is non-finite")
            }
            Self::NonFiniteTransform { piece } => {
                write!(f, "piece {piece:?} has a non-finite transform")
            }
            Self::NonFiniteUvScale { piece } => {
                write!(f, "piece {piece:?} has a non-finite UV scale")
            }
            Self::NonFiniteBounds => write!(f, "level bounds contain a non-finite component"),
            Self::InvalidTexture {
                key,
                width,
                height,
                rgba_len,
            } => write!(
                f,
                "texture {key:?} has invalid RGBA8 dimensions {width}x{height} ({rgba_len} bytes)"
            ),
            Self::InvalidMipChain {
                key,
                level,
                width,
                height,
                expected_width,
                expected_height,
            } => write!(
                f,
                "texture {key:?} shipped mip {level} is {width}x{height}, expected \
                 {expected_width}x{expected_height} for a standard mip pyramid"
            ),
            Self::TextureReference {
                draw,
                texture,
                textures,
            } => write!(
                f,
                "draw {draw:?} references texture {texture}, only {textures} available"
            ),
            Self::ParticleMaterialReference {
                system,
                material,
                materials,
            } => write!(
                f,
                "particle system {system:?} references material {material}, only {materials} available"
            ),
            Self::NoTextureStage { piece } => {
                write!(f, "piece {piece:?} resolved no renderable stage")
            }
            Self::CharacterKindMaterialCount {
                kind,
                pieces,
                materials,
            } => write!(
                f,
                "character kind {kind} has {pieces} mesh pieces but {materials} materials"
            ),
            Self::CharacterTextureReference {
                kind,
                texture,
                textures,
            } => write!(
                f,
                "character kind {kind} references texture {texture}, only {textures} available"
            ),
            Self::CharacterKindReference {
                character,
                kind,
                kinds,
            } => write!(
                f,
                "character {character} references kind {kind}, only {kinds} available"
            ),
            Self::EmptyClipPool { character } => {
                write!(f, "character {character} has an empty clip pool")
            }
            Self::ResourceMismatch => write!(
                f,
                "prepared level differs from the GPU resources created for it"
            ),
            Self::MissingPipeline { draw } => write!(
                f,
                "draw {draw:?} has no cached pipeline for its render-state key"
            ),
            Self::ZeroTargetSize => write!(f, "cannot render into a zero-sized target"),
            Self::ArithmeticOverflow { resource } => {
                write!(f, "{resource} size arithmetic overflow")
            }
            Self::LimitExceeded {
                resource,
                value,
                limit,
            } => write!(f, "{resource} value {value} exceeds device limit {limit}"),
        }
    }
}
impl std::error::Error for GpuError {}

impl PreparedLevel {
    /// Converts renderer-neutral pieces to packets and deduplicates textures by normalized key.
    /// Single-stage convenience: every draw gets exactly one [`PreparedStage`], built from the one
    /// `(texture, uv_scale, MaterialState)` given per piece -- the M2/M2.2 selected-stage model.
    /// Callers with a full multipass stage list want [`Self::from_multistage_pieces`] instead.
    pub fn from_pieces<I, S>(pieces: I, bounds: Obb3) -> Result<Self, GpuError>
    where
        I: IntoIterator<
            Item = (
                RenderPiece,
                S,
                DecodedTexture,
                [f32; 2],
                MaterialState,
                Floor,
            ),
        >,
        S: AsRef<str>,
    {
        let mut textures = Vec::new();
        let mut texture_keys = Vec::new();
        let mut texture_indices = BTreeMap::<String, usize>::new();
        let mut draws = Vec::new();
        for (piece, key, texture, uv_scale, state, floor) in pieces {
            let key = normalize_logical(key.as_ref());
            validate_texture(&key, &texture)?;
            let texture_index = if let Some(index) = texture_indices.get(&key) {
                *index
            } else {
                let index = textures.len();
                texture_indices.insert(key.clone(), index);
                texture_keys.push(key);
                textures.push(texture);
                index
            };
            draws.push(prepare_draw(piece, texture_index, uv_scale, state, floor)?);
        }
        let prepared = Self {
            draws: Arc::from(draws),
            textures: Arc::from(textures),
            bounds,
            texture_keys: Arc::from(texture_keys),
            lightmap: None,
            halos: Arc::from(Vec::new()),
            halo_material: None,
            particles: Arc::from(Vec::new()),
            particle_materials: Arc::from(Vec::new()),
            character_kinds: Arc::from(Vec::new()),
            characters: Arc::from(Vec::new()),
            shadow_material: None,
            grid_materials: Arc::new(GridMaterials::default()),
            event_particle_materials: Arc::from(Vec::new()),
        };
        prepared.validate()?;
        Ok(prepared)
    }

    /// Builds full multipass draw packets (M2.5 design doc §1-§4): one [`PreparedDraw`] per
    /// piece, each carrying every stage a [`crate::level::shader::ShaderDef::stage_list`] resolved
    /// (already texture-resolved by the caller, same contract as [`Self::from_pieces`]). `state`
    /// supplies the material-level `cull`/`surfaceparam` fields
    /// ([`MaterialState::cull`]/`trans`/`nonsolid`) shared by every stage; its own
    /// `blend`/`alpha_test`/`depth_*` fields are not consulted here -- a multi-stage draw's real
    /// per-stage state comes from `stage_inputs` instead. Every stage after the first has its
    /// `depth_write` forced off regardless of its own resolution (design doc §2).
    ///
    /// # Errors
    /// [`GpuError::NoTextureStage`] if a piece's stage list contains no
    /// [`StageTextureInput::Map`] entry at all (every real caller guarantees at least one; the
    /// shipped corpus's two materials whose stage 0 is `$lightmap` still have a later `map` stage
    /// -- `SHADER-CORPUS-CENSUS.md` §2).
    pub fn from_multistage_pieces<I, S>(pieces: I, bounds: Obb3) -> Result<Self, GpuError>
    where
        I: IntoIterator<Item = (RenderPiece, MaterialState, Vec<StageInput<S>>, Floor)>,
        S: AsRef<str>,
    {
        let mut textures = Vec::new();
        let mut texture_keys = Vec::new();
        let mut texture_indices = BTreeMap::<String, usize>::new();
        let mut draws = Vec::new();
        for (piece, state, stage_inputs, floor) in pieces {
            let piece_name = piece.name.clone();
            let geometry = prepare_geometry(piece)?;
            let mut stages = Vec::with_capacity(stage_inputs.len());
            for input in stage_inputs {
                if !input.uv_scale.iter().all(|value| value.is_finite()) {
                    return Err(GpuError::NonFiniteUvScale {
                        piece: piece_name.clone(),
                    });
                }
                let source = match input.texture {
                    StageTextureInput::Map { key, texture } => {
                        let key = normalize_logical(key.as_ref());
                        validate_texture(&key, &texture)?;
                        let index = if let Some(index) = texture_indices.get(&key) {
                            *index
                        } else {
                            let index = textures.len();
                            texture_indices.insert(key.clone(), index);
                            texture_keys.push(key);
                            textures.push(texture);
                            index
                        };
                        StageSource::Texture(index)
                    }
                    StageTextureInput::Lightmap => StageSource::Lightmap,
                };
                stages.push(PreparedStage {
                    source,
                    blend: input.blend,
                    uv_scale: input.uv_scale,
                    alpha_test: input.alpha_test,
                    depth_write: input.depth_write,
                    depth_equal: input.depth_equal,
                    clamp: input.clamp,
                    reflection: input.reflection,
                    no_mipmap: input.no_mipmap,
                    rgb_gen: input.rgb_gen,
                    alpha_gen: input.alpha_gen,
                    tcmod: input.tcmod,
                    zbias: input.zbias,
                });
            }
            // Design doc §2: every stage after the first has ZWRITEENABLE forced off, overriding
            // whatever its own `depthwrite`/blend resolution said.
            for stage in stages.iter_mut().skip(1) {
                stage.depth_write = false;
            }
            let Some(legacy_texture) = stages.iter().find_map(|stage| match stage.source {
                StageSource::Texture(index) => Some(index),
                StageSource::Lightmap => None,
            }) else {
                return Err(GpuError::NoTextureStage { piece: piece_name });
            };
            let legacy_uv_scale = stages
                .iter()
                .find(|stage| matches!(stage.source, StageSource::Texture(_)))
                .map_or([1.0, 1.0], |stage| stage.uv_scale);
            draws.push(PreparedDraw {
                name: geometry.name,
                vertices: geometry.vertices,
                indices: geometry.indices,
                texture: legacy_texture,
                model: geometry.model,
                uv_scale: legacy_uv_scale,
                state,
                centroid: geometry.centroid,
                floor,
                stages,
                folds_lightmap: false,
                polarity: geometry.polarity,
            });
        }
        let prepared = Self {
            draws: Arc::from(draws),
            textures: Arc::from(textures),
            bounds,
            texture_keys: Arc::from(texture_keys),
            lightmap: None,
            halos: Arc::from(Vec::new()),
            halo_material: None,
            particles: Arc::from(Vec::new()),
            particle_materials: Arc::from(Vec::new()),
            character_kinds: Arc::from(Vec::new()),
            characters: Arc::from(Vec::new()),
            shadow_material: None,
            grid_materials: Arc::new(GridMaterials::default()),
            event_particle_materials: Arc::from(Vec::new()),
        };
        prepared.validate()?;
        Ok(prepared)
    }

    /// Attach the level's baked lightmap atlas, so a stage carrying [`StageSource::Lightmap`] (or,
    /// pre-M2.5, the whole level's now-retired `lightmapped` toggle) has something real to sample.
    ///
    /// # Errors
    /// [`GpuError::InvalidTexture`] if the atlas buffer and its dimensions disagree.
    pub fn with_lightmap(mut self, atlas: DecodedTexture) -> Result<Self, GpuError> {
        validate_texture("__kdr_lightmap__", &atlas)?;
        self.lightmap = Some(Arc::new(atlas));
        Ok(self)
    }

    /// Attach the level's placed halos and the material they draw with.
    ///
    /// # Errors
    /// [`GpuError::InvalidTexture`] if the sprite texture's buffer and dimensions disagree.
    pub fn with_halos(
        mut self,
        instances: Vec<HaloInstance>,
        material: HaloMaterial,
    ) -> Result<Self, GpuError> {
        validate_texture("__kdr_halo__", &material.texture)?;
        self.halos = Arc::from(instances);
        self.halo_material = Some(Arc::new(material));
        Ok(self)
    }

    /// Attach the level's placed particle systems and the materials they draw with.
    ///
    /// # Errors
    /// [`GpuError::InvalidTexture`] if a material's texture buffer and dimensions disagree, or
    /// [`GpuError::ParticleMaterialReference`] if a system names a material that is not in
    /// `materials`.
    pub fn with_particles(
        mut self,
        systems: Vec<PlacedParticles>,
        materials: Vec<ParticleMaterial>,
    ) -> Result<Self, GpuError> {
        for material in &materials {
            validate_texture(
                &format!("__kdr_particle__{}", material.name),
                &material.texture,
            )?;
        }
        self.particles = Arc::from(systems);
        self.particle_materials = Arc::from(materials);
        self.validate()?;
        Ok(self)
    }

    /// Блок D: прикрепить материалы событийных эффектов ([`Self::event_particle_materials`]).
    ///
    /// Списка размещений рядом с ними нет и быть не может — что играть, решает игровое событие, а
    /// не карта; спрайты приходят каждый кадр снаружи, через
    /// [`GpuLevel::set_event_effect_sprites`]. Ровно та же форма, что у
    /// [`Self::with_grid_materials`], и по той же причине: движковое содержимое, разрешаемое один
    /// раз за загрузку.
    ///
    /// # Errors
    /// [`GpuError::InvalidTexture`] если растр материала не сходится со своими размерами.
    pub fn with_event_particle_materials(
        mut self,
        materials: Vec<ParticleMaterial>,
    ) -> Result<Self, GpuError> {
        for material in &materials {
            validate_texture(
                &format!("__kdr_event_particle__{}", material.name),
                &material.texture,
            )?;
        }
        self.event_particle_materials = Arc::from(materials);
        Ok(self)
    }

    /// Attach the level's whole population (M4.6): every distinct skin+material set
    /// (`kinds`, caller-supplied with raw texture keys/bytes still to be deduplicated -- same
    /// contract as [`Self::from_pieces`]'s per-piece texture input) plus every placed body
    /// (`characters`, each naming a 0-based index into `kinds`).
    ///
    /// Textures are folded into [`Self::textures`]/[`Self::texture_keys`] by normalized key, the
    /// SAME pool the level's own draws dedupe into -- several bodies sharing a skin, and a skin
    /// whose own pieces reuse one texture file, both collapse to one stored copy this way. Kind
    /// indices in `characters` are relative to `kinds` and get offset into the combined
    /// [`Self::character_kinds`] here, exactly like [`Self::merge`] does when combining two
    /// halves that both already carry a population.
    ///
    /// # Errors
    /// [`GpuError::InvalidTexture`] if a material's texture buffer and dimensions disagree, or any
    /// [`Self::validate`] error from the combined result (a kind/mesh piece-count mismatch, a
    /// dangling kind or texture reference, or an empty clip pool).
    pub fn with_characters(
        mut self,
        kinds: Vec<CharacterKindInput>,
        characters: Vec<PlacedCharacterInstance>,
    ) -> Result<Self, GpuError> {
        let kind_offset = self.character_kinds.len();
        let mut textures: Vec<DecodedTexture> = self.textures.to_vec();
        let mut texture_keys: Vec<String> = self.texture_keys.to_vec();
        let mut texture_indices: BTreeMap<String, usize> = texture_keys
            .iter()
            .cloned()
            .enumerate()
            .map(|(index, key)| (key, index))
            .collect();
        let mut character_kinds: Vec<CharacterKind> = self.character_kinds.to_vec();
        for kind in kinds {
            let mut materials = Vec::with_capacity(kind.materials.len());
            for material in kind.materials {
                let key = normalize_logical(&material.texture_key);
                validate_texture(&key, &material.texture)?;
                let index = *texture_indices.entry(key.clone()).or_insert_with(|| {
                    let index = textures.len();
                    texture_keys.push(key);
                    textures.push(material.texture);
                    index
                });
                materials.push(SkinPieceMaterial {
                    texture: index,
                    blend: material.blend,
                    alpha_test: material.alpha_test,
                });
            }
            character_kinds.push(CharacterKind {
                mesh: kind.mesh,
                materials,
            });
        }
        let mut all_characters: Vec<PlacedCharacterInstance> = self.characters.to_vec();
        for mut character in characters {
            character.kind += kind_offset;
            // A held prop is an ordinary kind in the same list, so it needs the same offset --
            // missing this would silently point every armed body at somebody else's mesh.
            character.held_kind = character.held_kind.map(|held| held + kind_offset);
            all_characters.push(character);
        }
        self.textures = Arc::from(textures);
        self.texture_keys = Arc::from(texture_keys);
        self.character_kinds = Arc::from(character_kinds);
        self.characters = Arc::from(all_characters);
        self.validate()?;
        Ok(self)
    }

    /// Attach the `person_complex_shadow` material every placed character's shadow draws with
    /// (`level/shadow_pass.rs`). Unlike [`Self::with_characters`] this carries no per-character
    /// data of its own -- every character in [`Self::characters`] shares this ONE material, so
    /// there is nothing here to index or deduplicate.
    pub fn with_character_shadows(mut self, material: ShadowMaterial) -> Self {
        self.shadow_material = Some(Arc::new(material));
        self
    }

    /// Attach the level's four tactical hex overlay materials (M5.3, `level/grid_pass.rs`).
    /// Engine-wide content resolved once per level load, so -- unlike halos/particles/the
    /// population -- there is no placement list alongside it here; [`GpuLevel::update_grid_overlay`]
    /// is what supplies the actual hex lists to draw, every frame, from outside [`PreparedLevel`].
    ///
    /// # Errors
    /// [`GpuError::InvalidTexture`] if any resolved layer's texture buffer and dimensions disagree.
    pub fn with_grid_materials(mut self, materials: GridMaterials) -> Result<Self, GpuError> {
        for (label, layer) in [
            ("path", &materials.path),
            ("front", &materials.front),
            ("joint", &materials.joint),
            ("land", &materials.land),
        ] {
            if let Some(layer) = layer {
                validate_texture(&format!("__kdr_grid_{label}__"), &layer.texture)?;
            }
        }
        self.grid_materials = Arc::new(materials);
        Ok(self)
    }

    /// Combines two [`PreparedLevel`]s built over the SAME `bounds` into one, deduplicating
    /// textures by their already-normalized key and remapping every texture reference in `other`'s
    /// draws into the combined index space. Level assembly uses this to combine materials that take
    /// M2.1's folded single-stage fast path ([`Self::from_pieces`]) with materials that need the
    /// M2.5 general multipass path ([`Self::from_multistage_pieces`]) into one renderable level
    /// (design doc §3). `self`'s own `lightmap`/`bounds` win; `other`'s are expected to match (both
    /// halves of one level share the same atlas and world bounds) but are not asserted equal here --
    /// callers that build both halves from the same level data naturally satisfy this.
    ///
    /// # Errors
    /// Any [`Self::validate`] error from either input or the combined result.
    pub fn merge(mut self, other: Self) -> Result<Self, GpuError> {
        self.validate()?;
        other.validate()?;
        let mut textures: Vec<DecodedTexture> = self.textures.to_vec();
        let mut texture_keys: Vec<String> = self.texture_keys.to_vec();
        let mut index_of: BTreeMap<String, usize> = texture_keys
            .iter()
            .cloned()
            .enumerate()
            .map(|(index, key)| (key, index))
            .collect();
        let mut remap = Vec::with_capacity(other.textures.len());
        for (key, texture) in other.texture_keys.iter().zip(other.textures.iter()) {
            let index = *index_of.entry(key.clone()).or_insert_with(|| {
                let index = textures.len();
                texture_keys.push(key.clone());
                textures.push(texture.clone());
                index
            });
            remap.push(index);
        }
        let mut draws: Vec<PreparedDraw> = self.draws.to_vec();
        for mut draw in other.draws.iter().cloned() {
            draw.texture = remap[draw.texture];
            for stage in &mut draw.stages {
                if let StageSource::Texture(index) = &mut stage.source {
                    *index = remap[*index];
                }
            }
            draws.push(draw);
        }
        self.draws = Arc::from(draws);
        self.textures = Arc::from(textures);
        self.texture_keys = Arc::from(texture_keys);
        // Halos are placement data rather than draw packets, so there is nothing to remap; the
        // half that has them wins. Level assembly attaches them once, after merging, so in
        // practice at most one side ever carries any.
        if self.halos.is_empty() && !other.halos.is_empty() {
            self.halos = other.halos;
            self.halo_material = other.halo_material;
        }
        // Particles are placement data too, and their material indices point into their OWN
        // material list rather than into `textures`, so the same "the half that has them wins"
        // rule holds -- taking both lists together would need the indices remapped.
        if self.particles.is_empty() && !other.particles.is_empty() {
            self.particles = other.particles;
            self.particle_materials = other.particle_materials;
        }
        // The population is placement data too (M4.6), but unlike halos/particles there can be
        // MANY bodies from either half (each level fragment's own spawn resolution), so both
        // halves' populations are combined rather than one "whichever side has one wins" pick.
        // Kind indices point into `textures` transitively (through each kind's own material
        // list), so `other`'s kinds need the SAME texture `remap` applied as `other`'s draws did
        // above, and `other`'s characters need their own `kind` index offset by how many kinds
        // `self` already had.
        let kind_offset = self.character_kinds.len();
        let mut character_kinds: Vec<CharacterKind> = self.character_kinds.to_vec();
        for mut kind in other.character_kinds.iter().cloned() {
            for material in &mut kind.materials {
                material.texture = remap[material.texture];
            }
            character_kinds.push(kind);
        }
        self.character_kinds = Arc::from(character_kinds);
        let mut characters: Vec<PlacedCharacterInstance> = self.characters.to_vec();
        for mut character in other.characters.iter().cloned() {
            character.kind += kind_offset;
            // Same reasoning as `with_characters`: a held prop indexes the same kind list.
            character.held_kind = character.held_kind.map(|held| held + kind_offset);
            characters.push(character);
        }
        self.characters = Arc::from(characters);
        // The shadow material is level-wide, shared by every character regardless of which half
        // placed them (module doc's own reasoning for `with_character_shadows`), so the same
        // "whichever side has one wins" rule as halos/particles applies -- there is no per-side
        // data to combine, only a single material to keep.
        if self.shadow_material.is_none() && other.shadow_material.is_some() {
            self.shadow_material = other.shadow_material;
        }
        // The grid overlay materials are engine-wide, same reasoning as the shadow material above:
        // whichever half already resolved them wins, since level assembly attaches them once
        // (`level/scene.rs`'s own load function), so in practice at most one side ever carries any.
        if self.grid_materials.is_empty() && !other.grid_materials.is_empty() {
            self.grid_materials = other.grid_materials;
        }
        // Блок D: материалы событийных эффектов — тоже движковое содержимое, и правило то же.
        if self.event_particle_materials.is_empty() && !other.event_particle_materials.is_empty() {
            self.event_particle_materials = other.event_particle_materials;
        }
        self.validate()?;
        Ok(self)
    }

    /// Validates externally assembled public packets before creating GPU resources.
    pub fn validate(&self) -> Result<(), GpuError> {
        if !self
            .bounds
            .axes
            .iter()
            .chain(self.bounds.half.iter())
            .chain(self.bounds.center.iter())
            .all(|value| value.is_finite())
        {
            return Err(GpuError::NonFiniteBounds);
        }
        if self.textures.len() != self.texture_keys.len() {
            return Err(GpuError::ResourceMismatch);
        }
        for (key, texture) in self.texture_keys.iter().zip(self.textures.iter()) {
            validate_texture(key, texture)?;
        }
        // Checked here rather than only in `with_particles`, because `merge` and struct-update
        // syntax can both produce a level whose systems and material list came from different
        // halves -- an out-of-range index would then be an out-of-bounds index in the pass.
        for placed in self.particles.iter() {
            if placed.material >= self.particle_materials.len() {
                return Err(GpuError::ParticleMaterialReference {
                    system: placed.system_name.clone(),
                    material: placed.material,
                    materials: self.particle_materials.len(),
                });
            }
        }
        // Checked here (not only in `with_characters`) for the same reason as particles above:
        // `merge`/struct-update syntax can assemble a kind whose mesh and material list came from
        // different sources, or a character naming a kind index or texture index nothing backs.
        for (kind_index, kind) in self.character_kinds.iter().enumerate() {
            let pieces = kind.mesh.pieces().len();
            if kind.materials.len() != pieces {
                return Err(GpuError::CharacterKindMaterialCount {
                    kind: kind_index,
                    pieces,
                    materials: kind.materials.len(),
                });
            }
            for material in &kind.materials {
                if material.texture >= self.textures.len() {
                    return Err(GpuError::CharacterTextureReference {
                        kind: kind_index,
                        texture: material.texture,
                        textures: self.textures.len(),
                    });
                }
            }
        }
        for (character_index, character) in self.characters.iter().enumerate() {
            if character.kind >= self.character_kinds.len() {
                return Err(GpuError::CharacterKindReference {
                    character: character_index,
                    kind: character.kind,
                    kinds: self.character_kinds.len(),
                });
            }
            // Checked for the same reason `kind` is: a held prop names an entry of the SAME kind
            // list, and `merge`/struct-update syntax can leave that index pointing past its end.
            if let Some(held) = character.held_kind {
                if held >= self.character_kinds.len() {
                    return Err(GpuError::CharacterKindReference {
                        character: character_index,
                        kind: held,
                        kinds: self.character_kinds.len(),
                    });
                }
            }
            if character.clip_pool.is_empty() {
                return Err(GpuError::EmptyClipPool {
                    character: character_index,
                });
            }
        }
        for draw in self.draws.iter() {
            if !draw.indices.len().is_multiple_of(3) {
                return Err(GpuError::InvalidIndexCount {
                    piece: draw.name.clone(),
                    count: draw.indices.len(),
                });
            }
            if draw.indices.len() > u32::MAX as usize {
                return Err(GpuError::IndexCountTooLarge {
                    piece: draw.name.clone(),
                    count: draw.indices.len(),
                });
            }
            if draw.texture >= self.textures.len() {
                return Err(GpuError::TextureReference {
                    draw: draw.name.clone(),
                    texture: draw.texture,
                    textures: self.textures.len(),
                });
            }
            if !draw.model.iter().all(|value| value.is_finite()) {
                return Err(GpuError::NonFiniteTransform {
                    piece: draw.name.clone(),
                });
            }
            if !draw.uv_scale.iter().all(|value| value.is_finite()) {
                return Err(GpuError::NonFiniteUvScale {
                    piece: draw.name.clone(),
                });
            }
            for (vertex, value) in draw.vertices.iter().enumerate() {
                if !value
                    .position
                    .iter()
                    .chain(value.uv.iter())
                    .chain(value.lm_uv.iter())
                    .chain(value.normal.iter())
                    .all(|value| value.is_finite())
                {
                    return Err(GpuError::NonFiniteVertex {
                        piece: draw.name.clone(),
                        vertex,
                    });
                }
            }
            if let Some(index) = draw
                .indices
                .iter()
                .copied()
                .find(|index| *index as usize >= draw.vertices.len())
            {
                return Err(GpuError::IndexOutOfRange {
                    piece: draw.name.clone(),
                    index,
                    vertices: draw.vertices.len(),
                });
            }
            if draw.stages.is_empty() {
                return Err(GpuError::NoTextureStage {
                    piece: draw.name.clone(),
                });
            }
            for stage in &draw.stages {
                if let StageSource::Texture(index) = stage.source {
                    if index >= self.textures.len() {
                        return Err(GpuError::TextureReference {
                            draw: draw.name.clone(),
                            texture: index,
                            textures: self.textures.len(),
                        });
                    }
                }
                if !stage.uv_scale.iter().all(|value| value.is_finite()) {
                    return Err(GpuError::NonFiniteUvScale {
                        piece: draw.name.clone(),
                    });
                }
            }
        }
        Ok(())
    }
}

/// Geometry-only half of draw preparation, shared by [`PreparedLevel::from_pieces`] (via
/// [`prepare_draw`]) and [`PreparedLevel::from_multistage_pieces`]: everything that does not
/// depend on which stage(s) a material resolves to.
struct PreparedGeometry {
    name: String,
    vertices: Vec<GpuVertex>,
    indices: Vec<u32>,
    model: [f32; 16],
    centroid: [f32; 3],
    polarity: FrontFacePolarity,
}

fn prepare_draw(
    piece: RenderPiece,
    texture: usize,
    uv_scale: [f32; 2],
    state: MaterialState,
    floor: Floor,
) -> Result<PreparedDraw, GpuError> {
    if !uv_scale.iter().all(|value| value.is_finite()) {
        return Err(GpuError::NonFiniteUvScale { piece: piece.name });
    }
    let geometry = prepare_geometry(piece)?;
    Ok(PreparedDraw {
        name: geometry.name,
        vertices: geometry.vertices,
        indices: geometry.indices,
        texture,
        model: geometry.model,
        uv_scale,
        state,
        centroid: geometry.centroid,
        floor,
        stages: vec![PreparedStage {
            source: StageSource::Texture(texture),
            blend: state.blend,
            uv_scale,
            alpha_test: state.alpha_test,
            depth_write: state.depth_write,
            depth_equal: state.depth_equal,
            // Review finding: this was hard-coded `false` (repeat), silently dropping
            // `clampmap` for every legacy-path material -- including every single-stage
            // `clampmap` material (e.g. all 48 shipped skybox faces, `level/skybox.rs`), none of
            // which reach `StageList::folds_to_lightmap_pair`'s own `clampmap` exclusion at all
            // (that predicate only ever runs on a two-stage sequence). `MaterialState::clamp` now
            // carries the selected stage's own resolution through.
            clamp: state.clamp,
            // `ShaderDef::base_material`/`selected_base_stage` never selects a `tcGen reflection`
            // stage (`ShaderStage::base_material`/`base_score` both reject one outright), so the
            // legacy single-stage path's one stage is never a reflection stage.
            reflection: false,
            no_mipmap: state.no_mipmap,
            // M2.6: `scene.rs`'s material-plan split only ever routes a stage with no dynamic
            // state ([`super::shader::RenderStage::has_dynamic_state`]) through this legacy path,
            // so these are always the "no animation" defaults here.
            rgb_gen: RgbGen::None,
            alpha_gen: AlphaGen::None,
            tcmod: Vec::new(),
            zbias: None,
        }],
        folds_lightmap: true,
        polarity: geometry.polarity,
    })
}

fn prepare_geometry(piece: RenderPiece) -> Result<PreparedGeometry, GpuError> {
    if !piece.indices.len().is_multiple_of(3) {
        return Err(GpuError::InvalidIndexCount {
            piece: piece.name,
            count: piece.indices.len(),
        });
    }
    if piece.indices.len() > u32::MAX as usize {
        return Err(GpuError::IndexCountTooLarge {
            piece: piece.name,
            count: piece.indices.len(),
        });
    }
    let model = engine_matrix3_to_glam(piece.world).to_cols_array();
    if !model.iter().all(|value| value.is_finite()) {
        return Err(GpuError::NonFiniteTransform { piece: piece.name });
    }
    // M2.7 item 1: voted once here, in the piece's own LOCAL space (positions/normals BEFORE
    // `model` is applied) -- exactly the space `SHADER-RENDER-STATE.md`'s winding measurement
    // used. Meaningless for `general/basis` geometry (`Floor::Numbered`, whose own convention is
    // already settled and left untouched), but computed uniformly for every piece since this
    // function does not see the caller's `floor` tag -- `effective_cull`/`effective_front_face`
    // are what actually gate its use to `Floor::Unassigned`.
    let polarity = vote_front_face_polarity(&piece.positions, &piece.normals, &piece.indices);
    // Local-space centroid (mean vertex position), before `model` is applied. A piece with no
    // vertices has none to average, so it falls back to the origin -- and unlike a non-empty piece
    // with a bad index, this does NOT get rejected below: zero indices trivially satisfies both the
    // multiple-of-3 check and the index-in-range check (there is nothing to be out of range), so an
    // empty piece reaches a real (degenerate, zero-index) draw with an origin centroid. Harmless in
    // practice -- an empty piece draws nothing -- but the fallback is reachable, not just defensive.
    let centroid = if piece.positions.is_empty() {
        [0.0, 0.0, 0.0]
    } else {
        let mut sum = [0.0_f32; 3];
        for position in &piece.positions {
            for (axis, value) in position.0.iter().enumerate() {
                sum[axis] += *value;
            }
        }
        let count = piece.positions.len() as f32;
        [sum[0] / count, sum[1] / count, sum[2] / count]
    };
    let mut vertices = Vec::with_capacity(piece.positions.len());
    for (vertex, position) in piece.positions.iter().enumerate() {
        let position = position.0;
        // Missing/short TexCoord2 channels fall back to a zeroed UV so untextured static geometry
        // still renders (the material's base/checkerboard texel) instead of aborting the whole
        // level. Extra UVs beyond the vertex count are ignored. File V origin is flipped once here.
        // File V origin is TOP-left, matching the decoded texture's row order, so V passes through
        // unchanged. Measured on the shipped corpus: for near-vertical faces the vertex higher in
        // the world carries the SMALLER V on 5135 of 5215 h_house faces (4362/4496 cityhall,
        // 7068/8065 china_town). Both UV sets come out of the same 44-byte vertex record and agree.
        //
        // M2 flipped V here and looked right only because it also rendered the world mirrored on Z
        // (the quaternion component-order bug); the two errors cancelled. Fixing the world
        // orientation left this flip uncompensated and turned every sign upside down.
        //
        // A piece with no UV falls back to zeros so untextured geometry still renders.
        let uv = piece
            .tex_coords
            .get(vertex)
            .map(|uv| uv.0)
            .unwrap_or([0.0, 0.0]);
        let lm_uv = piece
            .lightmap_uv
            .get(vertex)
            .map(|uv| uv.0)
            .unwrap_or([0.0, 0.0]);
        // Missing/short Normal3 channels fall back to a fixed up-facing normal (M2.5 Task 6/§5)
        // rather than a zero vector, which would make `reflection.wgsl`'s `normalize` produce NaN.
        // Both `general/basis` and every shipped `MASCEV04` mesh piece carry one for every vertex
        // in the whole 32-map corpus (see `GpuVertex::normal`'s doc comment for the measurement),
        // so this fallback is defensive, not something shipped data exercises.
        let normal = piece
            .normals
            .get(vertex)
            .map(|normal| normal.0)
            .unwrap_or([0.0, 0.0, 1.0]);
        if !position
            .iter()
            .chain(uv.iter())
            .chain(lm_uv.iter())
            .chain(normal.iter())
            .all(|value| value.is_finite())
        {
            return Err(GpuError::NonFiniteVertex {
                piece: piece.name,
                vertex,
            });
        }
        vertices.push(GpuVertex {
            position,
            uv,
            lm_uv,
            normal,
        });
    }
    if let Some(index) = piece
        .indices
        .iter()
        .copied()
        .find(|index| *index as usize >= vertices.len())
    {
        return Err(GpuError::IndexOutOfRange {
            piece: piece.name,
            index,
            vertices: vertices.len(),
        });
    }
    Ok(PreparedGeometry {
        name: piece.name,
        vertices,
        indices: piece.indices,
        model,
        centroid,
        polarity,
    })
}

fn validate_texture(key: &str, texture: &DecodedTexture) -> Result<(), GpuError> {
    validate_rgba_dims(key, texture.width, texture.height, texture.rgba.len())?;
    // M2.7 item 2: a shipped DDS mip chain's extra levels get the same dimension/byte-length
    // check as level 0 -- `Assets::texture_rgba` already validates these at decode time, but
    // `DecodedTexture` is a public type any caller can construct directly, so this is re-checked
    // here too (the same defense-in-depth this function already gave level 0).
    for (index, mip) in texture.shipped_mips.iter().enumerate() {
        let mip_key = format!("{key} (shipped mip {})", index + 1);
        validate_rgba_dims(&mip_key, mip.width, mip.height, mip.rgba.len())?;
        // Review finding: the check above only ever compared a mip against ITS OWN claimed
        // dimensions, never against level 0's -- a hand-built `DecodedTexture` (public fields, any
        // caller can construct one directly) carrying a mip that does not fit the standard
        // "halve, floor at 1" pyramid would pass this function and then panic inside
        // `wgpu::Queue::write_texture`, which expects exactly this shape. `shipped_mips[index]` is
        // mip level `index + 1` (level 0 is `texture.width`/`texture.height` themselves).
        let shift = u32::try_from(index + 1).unwrap_or(u32::MAX);
        let expected_width = texture.width.checked_shr(shift).unwrap_or(0).max(1);
        let expected_height = texture.height.checked_shr(shift).unwrap_or(0).max(1);
        if mip.width != expected_width || mip.height != expected_height {
            return Err(GpuError::InvalidMipChain {
                key: key.to_owned(),
                level: index + 1,
                width: mip.width,
                height: mip.height,
                expected_width,
                expected_height,
            });
        }
    }
    Ok(())
}

fn validate_rgba_dims(key: &str, width: u32, height: u32, rgba_len: usize) -> Result<(), GpuError> {
    let expected = usize::try_from(u64::from(width) * u64::from(height))
        .ok()
        .and_then(|pixels| pixels.checked_mul(4));
    if width == 0 || height == 0 || expected != Some(rgba_len) {
        return Err(GpuError::InvalidTexture {
            key: key.to_owned(),
            width,
            height,
            rgba_len,
        });
    }
    Ok(())
}

/// Performs every device-limit and checked-size check before GPU resource creation/upload.
/// It is public so tests and future callers can reject invalid data without a GPU device.
pub fn validate_gpu_requirements(
    prepared: &PreparedLevel,
    width: u32,
    height: u32,
    limits: &wgpu::Limits,
) -> Result<(), GpuError> {
    prepared.validate()?;
    validate_target_limits(width, height, limits)?;
    require_minimum("bind groups", u64::from(limits.max_bind_groups), 3)?;
    require_minimum(
        "bindings per bind group",
        u64::from(limits.max_bindings_per_bind_group),
        if prepared.lightmap.is_some() { 4 } else { 2 },
    )?;
    require_minimum(
        "non-sampler bindings",
        u64::from(limits.max_non_sampler_bindings),
        3,
    )?;
    let maps = if prepared.lightmap.is_some() { 2 } else { 1 };
    require_minimum(
        "sampled textures per shader stage",
        u64::from(limits.max_sampled_textures_per_shader_stage),
        maps,
    )?;
    require_minimum(
        "samplers per shader stage",
        u64::from(limits.max_samplers_per_shader_stage),
        maps,
    )?;
    require_minimum(
        "uniform buffers per shader stage",
        u64::from(limits.max_uniform_buffers_per_shader_stage),
        2,
    )?;
    require_minimum("vertex buffers", u64::from(limits.max_vertex_buffers), 1)?;
    require_minimum(
        "vertex attributes",
        u64::from(limits.max_vertex_attributes),
        4,
    )?;
    require_minimum(
        "vertex buffer array stride",
        u64::from(limits.max_vertex_buffer_array_stride),
        size_of::<GpuVertex>() as u64,
    )?;
    require_minimum(
        "inter-stage shader components",
        u64::from(limits.max_inter_stage_shader_components),
        if prepared.lightmap.is_some() { 4 } else { 2 },
    )?;
    require_minimum(
        "color attachments",
        u64::from(limits.max_color_attachments),
        1,
    )?;
    require_minimum(
        "color attachment bytes per sample",
        u64::from(limits.max_color_attachment_bytes_per_sample),
        4,
    )?;
    validate_uniform_buffer_limit("camera uniform", size_of::<CameraUniform>() as u64, limits)?;
    validate_uniform_buffer_limit("draw uniform", size_of::<DrawUniform>() as u64, limits)?;
    for (key, texture) in prepared.texture_keys.iter().zip(prepared.textures.iter()) {
        validate_texture_for_limits(key, texture, limits)?;
    }
    for draw in prepared.draws.iter() {
        validate_draw_for_limits(draw, limits)?;
    }
    Ok(())
}

fn validate_target_limits(width: u32, height: u32, limits: &wgpu::Limits) -> Result<(), GpuError> {
    if width == 0 || height == 0 {
        return Err(GpuError::ZeroTargetSize);
    }
    require_limit(
        "target/depth texture width",
        u64::from(width),
        u64::from(limits.max_texture_dimension_2d),
    )?;
    require_limit(
        "target/depth texture height",
        u64::from(height),
        u64::from(limits.max_texture_dimension_2d),
    )
}

fn require_limit(resource: &'static str, value: u64, limit: u64) -> Result<(), GpuError> {
    if value > limit {
        Err(GpuError::LimitExceeded {
            resource,
            value,
            limit,
        })
    } else {
        Ok(())
    }
}

fn require_minimum(resource: &'static str, available: u64, required: u64) -> Result<(), GpuError> {
    if available < required {
        Err(GpuError::LimitExceeded {
            resource,
            value: required,
            limit: available,
        })
    } else {
        Ok(())
    }
}

fn checked_bytes(resource: &'static str, count: usize, stride: usize) -> Result<u64, GpuError> {
    let count = u64::try_from(count).map_err(|_| GpuError::ArithmeticOverflow { resource })?;
    let stride = u64::try_from(stride).map_err(|_| GpuError::ArithmeticOverflow { resource })?;
    count
        .checked_mul(stride)
        .ok_or(GpuError::ArithmeticOverflow { resource })
}

/// Checked RGBA8 upload stride, exposed for allocation-free validation of hostile dimensions.
pub fn rgba8_bytes_per_row(width: u32) -> Result<u32, GpuError> {
    width.checked_mul(4).ok_or(GpuError::ArithmeticOverflow {
        resource: "RGBA bytes per row",
    })
}

/// Exact allocation size of wgpu 22's `create_buffer_init`: zero remains zero; nonzero contents
/// are rounded up to `COPY_BUFFER_ALIGNMENT` and therefore allocate at least four bytes.
pub fn buffer_init_allocation_size(raw_bytes: u64) -> Result<u64, GpuError> {
    if raw_bytes == 0 {
        return Ok(0);
    }
    let alignment = wgpu::COPY_BUFFER_ALIGNMENT;
    let mask = alignment - 1;
    let aligned = raw_bytes
        .checked_add(mask)
        .ok_or(GpuError::ArithmeticOverflow {
            resource: "buffer initialization allocation",
        })?
        & !mask;
    Ok(aligned.max(alignment))
}

fn validate_buffer_init_limit(
    resource: &'static str,
    raw_bytes: u64,
    limits: &wgpu::Limits,
) -> Result<(), GpuError> {
    let allocated = buffer_init_allocation_size(raw_bytes)?;
    require_limit(resource, allocated, limits.max_buffer_size)
}

fn validate_uniform_buffer_limit(
    resource: &'static str,
    raw_bytes: u64,
    limits: &wgpu::Limits,
) -> Result<(), GpuError> {
    let allocated = buffer_init_allocation_size(raw_bytes)?;
    require_limit(resource, allocated, limits.max_buffer_size)?;
    require_limit(
        resource,
        allocated,
        u64::from(limits.max_uniform_buffer_binding_size),
    )
}

fn validate_texture_for_limits(
    key: &str,
    texture: &DecodedTexture,
    limits: &wgpu::Limits,
) -> Result<(), GpuError> {
    validate_texture(key, texture)?;
    require_limit(
        "texture width",
        u64::from(texture.width),
        u64::from(limits.max_texture_dimension_2d),
    )?;
    require_limit(
        "texture height",
        u64::from(texture.height),
        u64::from(limits.max_texture_dimension_2d),
    )?;
    let _ = rgba8_bytes_per_row(texture.width)?;
    Ok(())
}

fn validate_draw_for_limits(draw: &PreparedDraw, limits: &wgpu::Limits) -> Result<(), GpuError> {
    let vertex_bytes = checked_bytes("vertex buffer", draw.vertices.len(), size_of::<GpuVertex>())?;
    let index_bytes = checked_bytes("index buffer", draw.indices.len(), size_of::<u32>())?;
    validate_buffer_init_limit("vertex buffer", vertex_bytes, limits)?;
    validate_buffer_init_limit("index buffer", index_bytes, limits)?;
    Ok(())
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct CameraUniform {
    view_projection: [f32; 16],
    /// The camera's own view matrix, without the projection (Task 6/§5): `reflection.wgsl` needs
    /// view space separately from clip space to derive its `tcGen reflection` UV, and this is
    /// where it reads it from. Every other level shader ignores the extra 64 bytes -- each WGSL
    /// module only declares the `CameraUniform` fields it actually reads (`base_texture.wgsl`,
    /// `lightmap.wgsl`, and `stage_lightmap.wgsl` all still declare just `view_projection`).
    view: [f32; 16],
    /// Diagnostic only ([`LightmapDebug`], `KDR_DEBUG_LIGHTMAP_ONLY`): when non-negative, every
    /// base-texture sample is REPLACED by this constant grey, so what survives to the framebuffer
    /// is the baked lightmap term alone. `-1.0` (the default) leaves every shader untouched.
    debug_base_override: f32,
    /// Explicit tail padding to a 16-byte multiple; WGSL's uniform layout rules require it and
    /// `bytemuck::Pod` requires the Rust struct to have no implicit gaps.
    _padding: [f32; 3],
}

/// The `KDR_DEBUG_LIGHTMAP_ONLY` diagnostic: renders the level's baked lightmap contribution ALONE,
/// with every base texture replaced by a flat grey. It answers the one question a normal capture
/// cannot -- whether the atlas actually carries localized pools of light under each lamp and
/// per-room interiors, or a flat wash. This is a debugging aid, NOT a fidelity mode: nothing about
/// it reproduces the original.
///
/// Both variants also suppress every stage of a multipass draw that is neither the first (base)
/// stage nor a `$lightmap` stage, so an additive or reflection stage cannot wash the result out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LightmapDebug {
    /// Normal rendering.
    #[default]
    Off,
    /// base := 1.0, so the shown value is `2 * light` -- exactly the term the engine's overbright
    /// multiply contributes to a white surface. Saturates wherever the atlas exceeds 0.5.
    Overbright,
    /// base := 0.5, the overbright's neutral point, so the shown value is the raw atlas texel with
    /// no saturation. Use this one to judge whether pools of light exist at all.
    Raw,
}

impl LightmapDebug {
    /// `KDR_DEBUG_LIGHTMAP_ONLY`: `raw` selects [`Self::Raw`]; any other non-empty value other than
    /// `0`/`off` selects [`Self::Overbright`]; unset selects [`Self::Off`].
    pub fn from_env() -> Self {
        match std::env::var("KDR_DEBUG_LIGHTMAP_ONLY") {
            Ok(value) => Self::from_value(&value),
            Err(_) => Self::Off,
        }
    }

    fn from_value(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "" | "0" | "off" | "false" => Self::Off,
            "raw" => Self::Raw,
            _ => Self::Overbright,
        }
    }

    /// What the shaders read as `CameraUniform::debug_base_override`.
    fn base_override(self) -> f32 {
        match self {
            Self::Off => -1.0,
            Self::Overbright => 1.0,
            Self::Raw => 0.5,
        }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct DrawUniform {
    model: [f32; 16],
    uv_scale: [f32; 2],
    /// Fragment discards when `alpha <= alpha_ref`; `-1.0` disables the test (design doc §3).
    alpha_ref: f32,
    /// `1.0` multiplies in the sampled lightmap texel as before; `0.0` substitutes the neutral
    /// gamma-space value `0.5` instead, which the lightmap shader's `base * light * 2` formula
    /// reproduces as exactly `base` (design doc §4 -- a `nolightmap` material without a second
    /// pipeline permutation). Ignored by the non-lightmapped pipeline.
    lightmap_enable: f32,
    /// M2.6 dynamic `tcMod rotate`/`scroll`, composed into one matrix (recon Q3) and applied to
    /// the already-`uv_scale`-scaled UV; the identity matrix for a stage with no dynamic `tcMod`.
    /// Embedded as a full `mat4x4` (matching `model`'s own representation) rather than a WGSL
    /// `mat3x3` purely to avoid that type's std140 column-padding subtleties -- the shader only
    /// ever reads `.xy` back out of a `vec4(uv, 0.0, 1.0)` transform. Appended AFTER
    /// `lightmap_enable` (not inserted earlier) so `lightmap.wgsl`'s pre-M2.6 `DrawUniform`
    /// declaration -- which only reads the first four fields -- keeps compiling unchanged against
    /// the same buffer.
    tex_transform: [f32; 16],
    /// M2.6 `rgbGen`/`alphaGen wave`'s per-draw grayscale-plus-alpha tint (recon Q1), multiplied
    /// onto the sampled texel in the fragment shader; `[1.0, 1.0, 1.0, 1.0]` (a no-op multiply,
    /// equivalent to the original's `COLOROP/ALPHAOP = SELECTARG1`) for a stage with no wave
    /// `rgbGen`/`alphaGen`.
    color_multiplier: [f32; 4],
}

/// The identity 4x4, used both for `DrawUniform::model` fallbacks elsewhere in this module and as
/// [`DrawUniform::tex_transform`]'s default for a non-animated stage.
const IDENTITY_MAT4: [f32; 16] = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

/// One resolved GPU-ready stage of a [`GpuDraw`], mirroring [`PreparedStage`] with its own
/// pipeline, texture reference, and per-stage uniform bind group (M2.5 design doc §2 -- "one draw
/// per stage").
struct GpuStageDraw {
    /// Index into [`GpuLevel::textures`]. For a [`StageSource::Lightmap`] stage this is an
    /// arbitrary valid texture of the SAME draw (its bind group carries the atlas regardless of
    /// which base texture it is, per [`StageSource`]'s doc comment) -- concretely, the owning
    /// [`PreparedDraw`]'s own [`PreparedDraw::texture`].
    texture: usize,
    /// Which of that texture's two bind-group variants to use (design doc §4): `true` picks the
    /// clamp-to-edge sampler, `false` the repeat sampler. Meaningless for a
    /// [`StageSource::Lightmap`] stage (the atlas always uses its own dedicated clamp sampler
    /// regardless of this flag).
    clamp: bool,
    /// Precomputed once (Task B5/M2.5 §2); looked up in [`GpuLevel::pipelines`] every frame
    /// instead of recomputed.
    pipeline_key: PipelineKey,
    /// Every draw's uniform is written once at creation and never again, EXCEPT a [`Floor::Sky`]
    /// draw's: [`GpuLevel::render`] rewrites just its `model` field here every frame so the cube
    /// stays centered on the current camera position (`Floor::Sky`'s own doc comment).
    uniform: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

struct GpuDraw {
    vertex: wgpu::Buffer,
    index: wgpu::Buffer,
    indices: u32,
    /// Every stage this draw executes, in order, over the same vertex/index buffers (design doc
    /// §2). Always at least one entry.
    stages: Vec<GpuStageDraw>,
    /// Whether this draw belongs in the back-to-front transparent pass rather than the
    /// material-grouped opaque pass (Task B6): a real alpha blend on ANY stage, or an explicit
    /// `surfaceparam trans`.
    transparent: bool,
    /// Which floor this draw belongs to (M2.4), filtered against [`FloorVisibility`] every frame.
    floor: Floor,
}
/// A decoded texture's two GPU bind-group variants (design doc §4): identical texture view and
/// (when the level has an atlas) identical atlas view/sampler, differing only in which sampler is
/// bound for the base texture itself -- repeat (`map`) or clamp-to-edge (`clampmap`). Building both
/// up front avoids a pipeline permutation for what design doc §4 calls "a per-stage sampler
/// selection, not a pipeline permutation."
struct GpuTexture {
    _texture: wgpu::Texture,
    wrap_bind_group: wgpu::BindGroup,
    clamp_bind_group: wgpu::BindGroup,
}
struct Depth {
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
}
/// The level's own fixed-format intermediate render target (design doc's blending-space decision):
/// every per-material/per-stage draw renders here, in [`LEVEL_COLOR_FORMAT`], regardless of what
/// format the caller's real surface (`frame.format`) uses. [`GpuLevel::render`] resolves this into
/// `frame.color` with a final full-screen blit, byte-preserving even when `frame.format` is sRGB
/// (see `present_blit.wgsl`).
struct ColorTarget {
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
}

/// Which compiled shader module a [`PipelineKey`] selects (M2.5 design doc §1-§3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum ShaderKind {
    /// Single-texture pass-through (`base_texture.wgsl`): the untouched M2/M2.2 no-lightmap draw,
    /// and every ordinary named-texture stage of a general M2.5 multipass draw.
    Texture,
    /// M2.1's folded base+lightmap 2x-overbright multiply (`lightmap.wgsl`) -- the legacy
    /// single-stage draw path ([`PreparedDraw::folds_lightmap`]) when the level has an atlas
    /// (design doc §3's fast path).
    FoldedLightmap,
    /// An ordinary `$lightmap` stage of a general M2.5 multipass draw (`stage_lightmap.wgsl`):
    /// samples the atlas via `lm_uv`, blended normally against the framebuffer -- NOT the fold.
    StageLightmap,
    /// A `tcGen reflection` stage of a general M2.5 multipass draw (`reflection.wgsl`, design doc
    /// §5, Task 6): the vertex shader derives its own UV from the view-space reflection vector
    /// instead of the vertex's stored UV, then samples an ordinary named texture. Takes priority
    /// over [`Self::Texture`]/[`Self::StageLightmap`] for a stage carrying
    /// [`PreparedStage::reflection`] -- the shipped corpus never combines it with
    /// [`StageSource::Lightmap`] in one stage (`SHADER-CORPUS-CENSUS.md` §4/§5).
    Reflection,
}

/// The subset of per-stage state that actually changes the `wgpu::RenderPipeline` (Task B5,
/// extended for M2.5 multipass). `alpha_test` is a per-stage uniform, not a pipeline permutation
/// (design doc §3); `trans`/`nonsolid`/`clamp` never reach the pipeline (`clamp` selects a bind
/// group instead, design doc §4). Folds [`BlendMode::ModulateOpaqueFallback`] into
/// [`PipelineBlend::Opaque`] since the legacy single-stage path draws it opaque (design doc §2's
/// deliberate exception). `front_face` (M2.7 item 1) varies per draw's [`FrontFacePolarity`] for
/// [`Floor::Unassigned`] draws -- unlike every other field here, it is not fixed for the whole
/// render pass anymore; see [`effective_front_face`]. `zbias` (M2.6) joins the key here rather
/// than as a per-draw uniform, since [`wgpu::DepthStencilState::bias`] is itself a pipeline-time
/// property in wgpu, matching the original's own `SetRenderState(D3DRENDERSTATE_ZBIAS, ...)` --
/// see [`depth_bias_for`] for the port's documented mapping decision (recon Q4: the original
/// delegates the actual out-of-spec `-1` value's meaning to the D3D7 driver).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct PipelineKey {
    shader: ShaderKind,
    blend: PipelineBlend,
    cull: CullMode,
    front_face: wgpu::FrontFace,
    depth_write: bool,
    depth_equal: bool,
    zbias: Option<i32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum PipelineBlend {
    Opaque,
    Blend {
        source: BlendFactor,
        destination: BlendFactor,
    },
}

/// The solid world triangles a halo's occlusion ray is traced against.
///
/// Takes the level's OPAQUE geometry only, in world space. Excluded, each for its own reason:
/// - transparent and additive draws, because a glowing lamp quad is exactly what a halo is mounted
///   on and must not block it (this is the port's reading of the original's unresolved trace mask;
///   see `logic::world_trace` and `oracle/KNOWN_DIVERGENCES.md`);
/// - `surfaceparam nonsolid`, the shipped flag for geometry that takes part in no collision;
/// - the skybox, which follows the camera and would occlude everything;
/// - every `general/basis` face tagged floor index `> 1` -- floor index `2` means "this level's
///   own roof cap", not a genuine second story ([`gameplay_trace_geometry`]'s own doc has the
///   corpus fact this rests on, and shares this exact exclusion for the same reason):
///   `sub_41DB40` tags such a face with flag bit 4, and `sub_425B50` skips a triangle whenever
///   `(flags & tracer_mask) != 0` -- the halo tracer's mask is 23, which contains 4. Measured on
///   `h_house`: without this, 18 of 24 halos read as occluded from the overview camera, every one
///   of them by a roof the frame does not even draw.
fn occlusion_geometry(prepared: &PreparedLevel) -> WorldTrace {
    WorldTrace::build(opaque_triangles(prepared, TraceMask::OPAQUE_GROUND, &[]))
}

/// The level's solid geometry for `logic::pick::pick_ray_world`'s own real-ray trace (M5.4 --
/// replaces the height-field ground march that picker previously fell back to;
/// `oracle/KNOWN_DIVERGENCES.md`'s M5.4 entry). **The vision line-of-sight check no longer
/// traces against this set**: KDR-107 settled the vision query's own face rule
/// ([ДИЗ sub_581CA0]/[ДИЗ sub_425B50], [`vision_trace_geometry`]'s doc) and it is NOT this
/// mask's rule -- vision now builds [`vision_trace_geometry`] instead.
///
/// **Deliberately its own, SEPARATE [`WorldTrace`], not a share of [`occlusion_geometry`]'s** --
/// [`GpuLevel`] (where [`occlusion_geometry`] lives) only exists once a render device does, while
/// this needs to exist the moment a [`crate::level::scene::GameScene`] loads, CPU-only, same as
/// every other field it builds at load time.
///
/// **Excludes floor index `> 1` (`exclude_upper_floors = true`), matching [`occlusion_geometry`]'s
/// own rule -- reversed from this function's FIRST cut, which kept roofs in on the theory that a
/// real upper story ought to block a ray.** That theory does not hold for this data:
/// `docs`'s own basis-floor-index finding (`recon/…`, this crate's memory
/// `kdr-basis-face-floor-index`) settled that floor index `2` means "this level's own roof cap",
/// not "a second story" -- every shipped map's `general/basis` uses `{1, 2}` for exactly that, no
/// third value, no genuine multi-story stack. **Measured, not assumed**: with roofs left IN, a
/// `4800`-ray sweep from this port's own default overview camera (`tests/logic_pick.rs`) found
/// `99-100%` of picks changed hex versus the height-field march on every sampled interior level --
/// the real trace was hitting the OUTSIDE of the roof on nearly every ray, the exact "halo blocked
/// by a roof the frame does not even draw" failure mode [`occlusion_geometry`]'s own doc already
/// names, just for picking instead of halos. Excluding floor `> 1` here dropped that to
/// `52.2%`/`64.9%`/`94.7%` (`h_house`/`china_town`/`cybercenter`, `tests/logic_pick.rs`) --
/// closer to, but still ABOVE, the ORIGINAL wall-only measurement (`50.2%`/`66.0%`/`30.4%`), which
/// `tests/logic_pick.rs`'s own `through_a_solid_wall_column` check reproduces exactly as a sanity
/// check on this harness. `cybercenter`'s own gap (`94.7%` vs `30.4%`) is real, not a bug:
/// `oracle/KNOWN_DIVERGENCES.md`'s M5.4 entry records why (a real triangle trace also resolves a
/// click against decorative clutter/uneven ground the height field never modeled at all, only
/// ~3k triangles' worth of level on `cybercenter` but dense enough at ground level to shift many
/// picks by less than one hex, which the "changed hex at all" metric still counts). Otherwise identical to
/// [`occlusion_geometry`] (opaque, solid, non-sky only) -- the CURSOR's own treatment of
/// transparency and `nonsolid` is still this port's shared-with-halos reading; the VISION
/// query's rule is no longer guessed here at all, see [`vision_trace_geometry`].
pub fn gameplay_trace_geometry(prepared: &PreparedLevel) -> WorldTrace {
    WorldTrace::build(opaque_triangles(prepared, TraceMask::OPAQUE_GROUND, &[]))
}

/// The geometry the camera's own focus search measures clearance against
/// ([`crate::logic::camera_focus::choose_focus_direction`]'s `clearance`, the original's
/// `sub_4939E0`).
///
/// **Its own trace, and deliberately a WIDER one than [`gameplay_trace_geometry`]'s** -- this is
/// the one tracer mask in this crate whose bits are recovered rather than guessed:
///
/// ```text
/// [ДИЗ] 0x493CCC  push 4                  ; sub_4939E0 asks the level's tracer with mask = 4
/// [ДИЗ] 0x493DF6..0x493E02 push 4 / call 0x433960 ; and the entity walk with the same 4
/// ```
///
/// `sub_425B50` keeps a face when `flags == 0 || (flags & mask) == 0`, and `sub_41DB40` is what
/// writes that per-face flag byte at level-load end -- one byte per `general/basis` face:
///
/// ```text
/// [ДИЗ] sub_41DB40   material[+1841] != 0     -> |= 1
///                    material[+1848] < 0      -> |= 2
///                    face[+12] > 1            -> |= 4     ; the upper-floor / roof-cap tag
///                    material[+1848] & 0x400  -> |= 8
/// ```
///
/// So mask `4` skips the roof cap and **nothing else**: the camera's clearance ray is stopped by
/// glass, by `surfaceparam nonsolid` decoration, by every material bit the cursor's own mask
/// `103 = 0x67` and the halo's `23 = 0x17` filter out. That is the whole difference between this
/// function and [`gameplay_trace_geometry`], and it is why the two cannot share one trace.
///
/// Measured consequence on `h_house` (`docs/audit/recon-l7-scene-start-camera-side.md` §5б): with
/// the opaque-only trace, six of the search's sixteen candidates hit nothing at all within `150`
/// and tie at the same score, so the side was decided by the smoothing kernel's tail rather than by
/// the level.
#[must_use]
pub fn camera_clearance_geometry(prepared: &PreparedLevel) -> WorldTrace {
    WorldTrace::build(opaque_triangles(prepared, TraceMask::CAMERA_CLEARANCE, &[]))
}

/// Which draws a [`opaque_triangles`] walk keeps -- this crate's stand-in for the original tracer's
/// per-face flag byte (`sub_41DB40`) and caller-supplied mask (`sub_425B50`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TraceMask {
    /// Skip `surfaceparam nonsolid` and transparent/additive draws. Set for the halo and gameplay
    /// traces (this port's own reading of masks `23`/`103`, unchanged), CLEAR for the camera --
    /// see [`camera_clearance_geometry`] for the disassembly that settles the camera's `4` --
    /// and CLEAR for the vision trace, whose own query mask is `1`
    /// ([`vision_trace_geometry`]'s doc).
    opaque_only: bool,
    /// Skip `general/basis` faces tagged floor index `> 1` -- the original's flag bit `4`, which
    /// the halo, gameplay and camera masks all contain and the vision mask deliberately does
    /// not ([ДИЗ sub_581CA0]/[ДИЗ sub_425B50], [`vision_trace_geometry`]'s doc).
    exclude_upper_floors: bool,
}

impl TraceMask {
    /// Halo occlusion and the gameplay cursor/vision trace.
    const OPAQUE_GROUND: Self = Self {
        opaque_only: true,
        exclude_upper_floors: true,
    };
    /// `sub_4939E0`'s own mask `4`.
    const CAMERA_CLEARANCE: Self = Self {
        opaque_only: false,
        exclude_upper_floors: true,
    };
    /// The vision line-of-sight trace's own mask ([`vision_trace_geometry`]'s doc has the
    /// disassembly): the original's vision query mask is `1` and a face BLOCKS unless its
    /// flag byte has bit 0 -- so neither the transparent/nonsolid skip nor the upper-floor
    /// skip that the halo/cursor masks apply applies here. Everything level-shaped blocks.
    const VISION: Self = Self {
        opaque_only: false,
        exclude_upper_floors: false,
    };
}

/// The level's solid geometry for `logic::vision::body_visible`'s own real-ray trace (KDR-107).
/// The gameplay trace the vision consumers used before answered "visible" through the `h_house`
/// ambush house: [`gameplay_trace_geometry`]'s own exclusions (floor `> 1`,
/// transparent/nonsolid) are the HALO/CURSOR masks' rules, not the vision query's.
///
/// **Its own trace, separate from [`gameplay_trace_geometry`]'s** -- the same reason that one
/// is separate from [`camera_clearance_geometry`]: the vision query's face rule differs from
/// both.
///
/// ```text
/// [ДИЗ sub_581CA0] запрос видимости: kind = 1 (v9[0] = 1); kind уходит маской в уровень
/// [ДИЗ sub_425B50] грань блокирует, когда флаг==0 || (флаг & маска)==0 -- маска перечисляет
///                  КАТЕГОРИИ, которые луч ИГНОРИРУЕТ
/// [ДИЗ sub_41DB40] флаг грани: бит0 = шейдер[+1841]!=0, бит1 = (char)шейдер[+1848]<0,
///                  бит2 = грань[+12]>1 (этаж), бит3 = слово[шейдер+1848]&0x400
/// ```
///
/// With mask `1` only bit-0 faces pass through: roof caps and upper-floor faces (bit 2),
/// transparent faces (bit 1) and `nonsolid` faces (bit 3) ALL block vision. Hence the empty
/// exclusions here -- everything level-shaped stays in, and the only faces the port drops are
/// its own skybox construction (`Floor::Sky`), which is not level data at all.
///
/// **Recorded divergence**: the bit-0 exception itself is NOT modeled -- which shipped shader
/// directive drives `+1841` was never resolved (corpus note 2026-07-31, still unresolved; the
/// writer is `sub_4B2E00`, `+1841` = stage 0's own flag byte). If some sight-relevant faces
/// turn out to be bit-0 (window glass is the candidate), the original sees through them and
/// this trace still blocks -- the conservative direction for the KDR-107 complaint ("видно
/// сквозь стены"), never the opposite.
#[must_use]
pub fn vision_trace_geometry(prepared: &PreparedLevel, skip_draws: &[usize]) -> WorldTrace {
    // ⭐ KDR-107-двери: анимируемые детали (створки дверей) в статичный трейс не попадают
    // вовсе — [ДИЗ sub_427D40] статичное октодерево оригинала дверей не содержит, их обходит
    // резервный проход по объектам уровня и по ЖИВОЙ матрице (sub_427EE0 → sub_4282E0 пишет
    // +595/+611 из фазы). Живую половину строит сцена
    // ([`crate::level::scene::GameScene::vision_occluded`]) поверх сырых граней
    // [`draw_raw_triangles`]. Статичные не-анимированные объекты (ящики, стеллажи) остаются
    // здесь: у оригинала их блокировку даёт тот же объектный обход с тем же ответом «закрытый
    // объект блокирует», расхождения в ответе нет.
    WorldTrace::build(opaque_triangles(prepared, TraceMask::VISION, skip_draws))
}

/// The shared triangle-collection walk [`occlusion_geometry`], [`gameplay_trace_geometry`],
/// [`vision_trace_geometry`] and [`camera_clearance_geometry`] build their own [`WorldTrace`]
/// from; `mask` is the only difference
/// between the three callers, and `skip_draws` (индексы дроу, целиком выброшенные из обхода)
/// отличает vision-маску с её живыми дверями от остальных масок.
fn opaque_triangles(
    prepared: &PreparedLevel,
    mask: TraceMask,
    skip_draws: &[usize],
) -> Vec<[[f32; 3]; 3]> {
    let mut triangles = Vec::new();
    for (draw_index, draw) in prepared.draws.iter().enumerate() {
        if skip_draws.contains(&draw_index) {
            continue;
        }
        // The skybox is this port's own construction, not level data (see `Floor::Sky`), so it is
        // in no tracer's face list at all -- excluded for every mask, not by one.
        if draw.floor == Floor::Sky {
            continue;
        }
        if mask.opaque_only && (draw.state.nonsolid || !trace_blocks(&draw.state, &draw.stages)) {
            continue;
        }
        if mask.exclude_upper_floors && matches!(draw.floor, Floor::Numbered(index) if index > 1) {
            continue;
        }
        let model = Mat4::from_cols_array(&draw.model);
        let position = |index: u32| {
            let vertex = draw.vertices[index as usize].position;
            model.transform_point3(Vec3::from(vertex)).to_array()
        };
        for corners in draw.indices.chunks_exact(3) {
            triangles.push([
                position(corners[0]),
                position(corners[1]),
                position(corners[2]),
            ]);
        }
    }
    triangles
}

/// Грани ОДНОГО дроу в СЫРОМ кадре меша — вершины без всякой матрицы. Это тот кадр, в котором
/// детали объекта держит оригинал ([ДИЗ sub_4B29D0]: вершины деталей читаются без матриц,
/// объектную матрицу применяет сама трасса, переводя сегмент обратной `+611`), и в котором их
/// держит живая половина дверного трейса сцены: мировая матрица детали =
/// `выборка дорожки × локальная` (тот же состав, что у `GameScene::door_part_pushes`),
/// обратной к ней сегмент переводится на каждом запросе.
#[must_use]
pub fn draw_raw_triangles(prepared: &PreparedLevel, draw_index: usize) -> Vec<[[f32; 3]; 3]> {
    let Some(draw) = prepared.draws.get(draw_index) else {
        return Vec::new();
    };
    let mut triangles = Vec::with_capacity(draw.indices.len() / 3);
    for corners in draw.indices.chunks_exact(3) {
        triangles.push([
            draw.vertices[corners[0] as usize].position,
            draw.vertices[corners[1] as usize].position,
            draw.vertices[corners[2] as usize].position,
        ]);
    }
    triangles
}

/// The wgpu blend state one [`PipelineBlend`] asks for. Shared by the per-stage pipelines, the
/// halo pass, and `crate::level::skin_pass::SkinPass` (M4.6's own per-`BlendMode` pipeline
/// dedup), so all three read `blendfunc` the same way.
pub(crate) fn blend_state(blend: PipelineBlend) -> Option<wgpu::BlendState> {
    match blend {
        PipelineBlend::Opaque => Some(wgpu::BlendState::REPLACE),
        PipelineBlend::Blend {
            source,
            destination,
        } => {
            let component = wgpu::BlendComponent {
                src_factor: wgpu_blend_factor(source),
                dst_factor: wgpu_blend_factor(destination),
                operation: wgpu::BlendOperation::Add,
            };
            Some(wgpu::BlendState {
                color: component,
                alpha: component,
            })
        }
    }
}

pub(crate) fn pipeline_blend(mode: BlendMode) -> PipelineBlend {
    match mode {
        BlendMode::Opaque | BlendMode::ModulateOpaqueFallback { .. } => PipelineBlend::Opaque,
        BlendMode::Blend {
            source,
            destination,
        } => PipelineBlend::Blend {
            source,
            destination,
        },
    }
}

/// Which compiled shader a stage renders with (design doc §3): [`PreparedDraw::folds_lightmap`]
/// draws use the level-wide fold/no-fold choice unchanged from M2.1/M2.2 (independent of
/// [`StageSource`], since the legacy path's one stage always carries [`StageSource::Texture`] and
/// is never a reflection stage -- `prepare_draw` always sets `reflection: false`); every other
/// stage picks [`ShaderKind::Reflection`] when it carries `tcGen reflection` (Task 6/§5), otherwise
/// by its own [`StageSource`].
fn shader_kind_for(
    folds_lightmap: bool,
    lightmap_present: bool,
    source: StageSource,
    reflection: bool,
) -> ShaderKind {
    if folds_lightmap {
        if lightmap_present {
            ShaderKind::FoldedLightmap
        } else {
            ShaderKind::Texture
        }
    } else if reflection {
        ShaderKind::Reflection
    } else {
        match source {
            StageSource::Texture(_) => ShaderKind::Texture,
            StageSource::Lightmap => ShaderKind::StageLightmap,
        }
    }
}

/// [`Floor::Sky`] never writes depth regardless of what its `.shader` resolved (design note in
/// `Floor::Sky`'s own doc comment): it is re-centered on the camera every frame, so its own
/// clip-space depth is meaningless for occluding anything else, and forcing the write off means
/// real level geometry always occludes it correctly no matter which order the opaque bucket
/// happens to draw them in (`gpu.rs`'s `draw_order` does not sort the opaque bucket at all).
fn pipeline_key_for_stage(
    stage: &PreparedStage,
    folds_lightmap: bool,
    lightmap_present: bool,
    cull: CullMode,
    front_face: wgpu::FrontFace,
    floor: Floor,
) -> PipelineKey {
    PipelineKey {
        shader: shader_kind_for(
            folds_lightmap,
            lightmap_present,
            stage.source,
            stage.reflection,
        ),
        blend: pipeline_blend(stage.blend),
        cull,
        front_face,
        depth_write: stage.depth_write && floor != Floor::Sky,
        depth_equal: stage.depth_equal,
        zbias: stage.zbias,
    }
}

/// `zbias`'s D3D7 `SetRenderState(D3DRENDERSTATE_ZBIAS, ...)` mapped onto wgpu's depth-bias state
/// (M2.6, recon Q4). **Documented port decision, not a recovered fact**: the original copies the
/// shader's literal `int` verbatim with no compiler-side remap (every shipped occurrence is
/// exactly `-1`), and D3D7 documents `ZBIAS` as `0..16` -- a literal `-1` is out of spec, and its
/// real behavior was whatever the specific 2003-era driver did with it, which recon explicitly
/// could not recover from `kdgame.exe`'s own code (a driver/runtime question, not an engine-code
/// one). This port reads `zbias`'s presence as "pull this stage's depth slightly toward the
/// viewer" -- the only reading that makes visual sense for the decal/effect materials that use it
/// (all 38 shipped occurrences are stage-0 tracer/muzzle-flash/hit-spark decals in
/// `Shaders.sys/effects.shader`) -- and scales the constant bias by the literal value so a
/// different literal (never shipped, but parseable) still produces a proportionally different
/// bias rather than an arbitrary fixed one. See `oracle/KNOWN_DIVERGENCES.md` for this decision
/// recorded as an explicit choice.
fn depth_bias_for(zbias: Option<i32>) -> wgpu::DepthBiasState {
    match zbias {
        Some(value) => wgpu::DepthBiasState {
            constant: value.saturating_mul(2),
            slope_scale: 0.0,
            clamp: 0.0,
        },
        None => wgpu::DepthBiasState::default(),
    }
}

/// M2.6 per-frame evaluation for one [`PreparedStage`] with
/// [`PreparedStage::has_per_frame_animation`] `true`: the CPU-evaluated `tex_transform`/
/// `color_multiplier` pair `GpuLevel::render` writes into that stage's [`DrawUniform`] every
/// frame. Evaluating on the CPU once per draw per frame mirrors the original exactly -- one
/// `SetRenderState`/`SetTransform` call per stage per draw (recon Q1/Q3), not a per-vertex or
/// per-fragment GPU computation.
fn evaluate_stage_animation(stage: &PreparedStage, clock_seconds: f32) -> ([f32; 16], [f32; 4]) {
    let mut color_multiplier = [1.0_f32, 1.0, 1.0, 1.0];
    if let RgbGen::Wave(spec) = stage.rgb_gen {
        // Recon Q1 (`sub_4B41E0`): "packed as a GRAYSCALE RGB (R=G=B=byte)".
        let grey = quantize_wave_byte(wave::evaluate(spec.func, spec.params, clock_seconds));
        color_multiplier[0] = grey;
        color_multiplier[1] = grey;
        color_multiplier[2] = grey;
    }
    if let AlphaGen::Wave(spec) = stage.alpha_gen {
        color_multiplier[3] =
            quantize_wave_byte(wave::evaluate(spec.func, spec.params, clock_seconds));
    }
    (
        tex_transform_matrix(&stage.tcmod, clock_seconds),
        color_multiplier,
    )
}

/// `clamp_round(value * 255.0, 0, 255)`, reproduced as a `[0.0, 1.0]` fraction of 255 (recon Q1's
/// `sub_4B41E0` byte quantization) so the CPU-evaluated multiplier matches the original's
/// byte-precision `D3DCOLOR`, rather than passing the raw unclamped wave value straight through.
fn quantize_wave_byte(value: f32) -> f32 {
    f32::from((value * 255.0).round().clamp(0.0, 255.0) as u8) / 255.0
}

/// Composes this stage's dynamic `tcMod rotate`/`scroll` chain into one texture-transform matrix,
/// evaluated at `clock_seconds` (M2.6, recon Q3). Applied to the UV AFTER the static
/// [`PreparedStage::uv_scale`] multiply (recon Q3: "the dynamic scroll/rotate matrix applied on
/// top of those already-scaled UVs every frame") -- see `base_texture.wgsl`/`stage_lightmap.wgsl`
/// for where the two combine.
///
/// Composition order: each entry is composed onto the accumulator via LEFT-multiply, in the
/// stage's own source order (`acc = step * acc`), reproducing the engine's own per-entry
/// "compose onto the accumulator" chain (recon Q3's `sub_4B3C80`) rather than assuming a fixed
/// rotate-then-scroll priority. Verified against the real shipped corpus (not just the two
/// recon examples): 29 stages combine `rotate` and `scroll` on one stage, and the source order is
/// NOT always rotate-then-scroll (e.g. `Shaders/club_out.shader`'s `COClub_CrystalShad` writes
/// `scroll` before `rotate`) -- so this function must not special-case either directive's
/// priority, only its own source position.
fn tex_transform_matrix(tcmod: &[TcModEntry], clock_seconds: f32) -> [f32; 16] {
    let mut acc = Mat4::IDENTITY;
    for entry in tcmod {
        let step = match *entry {
            TcModEntry::Rotate { degrees_per_second } => {
                // angle = speed * time * pi/180 (recon Q3), rotated around the UV center (0.5,0.5).
                let angle = degrees_per_second * clock_seconds * std::f32::consts::PI / 180.0;
                Mat4::from_translation(Vec3::new(0.5, 0.5, 0.0))
                    * Mat4::from_rotation_z(angle)
                    * Mat4::from_translation(Vec3::new(-0.5, -0.5, 0.0))
            }
            TcModEntry::Scroll { speed_uv } => {
                // offset = speed * time (recon Q3), written into the translation row directly.
                Mat4::from_translation(Vec3::new(
                    speed_uv[0] * clock_seconds,
                    speed_uv[1] * clock_seconds,
                    0.0,
                ))
            }
        };
        acc = step * acc;
    }
    acc.to_cols_array()
}

/// `SHADER-RENDER-STATE.md`'s winding-convention corpus measurement (M2.2 A1) covers only
/// `general/basis` triangles -- [`Floor::Numbered`] draws -- and settles `front_face: Cw` there,
/// decisively (98.46% one-sided). M2.2/M2.6 re-ran the same measurement over placed-object
/// geometry ([`Floor::Unassigned`]) in aggregate and got 80.4% / 19.4%, short of the plan's 90/10
/// gate, and forced `CullMode::None` there unconditionally rather than risk rendering 1 in 5
/// object triangles inside-out under one global `front_face`.
///
/// The recon doc's "Object-mesh winding — second measurement round" (M2.7) found that aggregate
/// figure is not per-triangle noise: it is bimodal **per shared-mesh asset** (99.82% of connected
/// components have zero internal winding conflicts across their own shared edges), so a per-piece
/// majority vote is safe where a single global choice was not -- see [`super::winding`]. This
/// resolves `cull` per draw using that vote ([`PreparedDraw::polarity`], computed once at prepare
/// time by [`prepare_geometry`]): a majority-polarity [`Floor::Unassigned`] piece now honors its
/// material's `cull` exactly like `general/basis` does; a [`FrontFacePolarity::Ambiguous`] piece
/// (the recon doc's ~6.10% mixed bucket -- plausibly intentionally double-sided glass/foliage/decal
/// geometry) still forces `CullMode::None`, unchanged from M2.2/M2.6. [`Floor::Sky`] is also always
/// two-sided (its own doc comment): the camera-following cube's winding was never measured and
/// does not need culling to look right.
fn effective_cull(cull: CullMode, floor: Floor, polarity: FrontFacePolarity) -> CullMode {
    match floor {
        Floor::Numbered(_) => cull,
        Floor::Sky => CullMode::None,
        Floor::Unassigned => match polarity {
            FrontFacePolarity::Ambiguous => CullMode::None,
            FrontFacePolarity::MatchesBasis | FrontFacePolarity::Reversed => cull,
        },
    }
}

/// The [`wgpu::FrontFace`] that pairs with [`effective_cull`]'s decision for the same draw.
/// `general/basis` (`Floor::Numbered`) and [`Floor::Sky`] keep the single `Cw` convention
/// `SHADER-RENDER-STATE.md`'s "Winding convention" section settled (Sky is always two-sided, so
/// its front face is a don't-care, fixed at `Cw` only to avoid an extra, meaningless pipeline
/// permutation). A [`Floor::Unassigned`] piece uses its own [`FrontFacePolarity`]: `MatchesBasis`
/// means this piece's stored winding agrees with the basis convention (`Cw` is its front face
/// too); `Reversed` means it consistently disagrees, so `Ccw` is its front face instead --
/// [`super::winding`]'s own doc comment notes this port cannot tell whether the ~14% "Reversed"
/// minority's winding or its normals were the original authoring mistake, but it does not need to:
/// a per-asset polarity flag is enough to choose which of `Cw`/`Ccw` this asset's `cull back`
/// should mean. `Ambiguous` is paired with `CullMode::None` by [`effective_cull`], so its front
/// face is a don't-care too -- fixed at `Cw` for the same reason as Sky.
fn effective_front_face(floor: Floor, polarity: FrontFacePolarity) -> wgpu::FrontFace {
    match floor {
        Floor::Numbered(_) | Floor::Sky => wgpu::FrontFace::Cw,
        Floor::Unassigned => match polarity {
            FrontFacePolarity::Reversed => wgpu::FrontFace::Ccw,
            FrontFacePolarity::MatchesBasis | FrontFacePolarity::Ambiguous => wgpu::FrontFace::Cw,
        },
    }
}

/// Per-texture `nomipmap` resolution (M2.7 item 2): `true` at index `i` when ANY stage of ANY
/// draw that samples `prepared.textures[i]` carries [`PreparedStage::no_mipmap`]. See
/// [`GpuLevel::create`]'s own call site for why "any consumer says `nomipmap`" is the merge rule.
/// Indexes defensively (`Vec::get_mut`) rather than assuming every stage's texture index is in
/// range -- true today ([`PreparedLevel::validate`] already enforces it before this runs), but
/// this crate stays panic-free on data paths regardless.
fn texture_no_mipmap_flags(draws: &[PreparedDraw], texture_count: usize) -> Vec<bool> {
    let mut flags = vec![false; texture_count];
    for draw in draws {
        for stage in &draw.stages {
            if let StageSource::Texture(index) = stage.source {
                if stage.no_mipmap {
                    if let Some(flag) = flags.get_mut(index) {
                        *flag = true;
                    }
                }
            }
        }
    }
    flags
}

/// Which [`PreparedLevel::textures`] indices [`GpuLevel::render`]'s `draw_one` (`self.textures[stage.texture]`)
/// can ever look up -- every [`StageSource::Texture`] any [`PreparedDraw`]'s any stage carries,
/// nothing else. (M4.7 review: [`PreparedLevel::with_characters`] folds a body's skin textures
/// into this SAME pool by normalized key -- `oracle/KNOWN_DIVERGENCES.md`'s M4.6 entry -- so a
/// character-only texture (sampled only by `crate::level::skin_pass::SkinPass`'s own, separate GPU
/// upload, never by a level draw) still occupies a slot here; see the texture-creation loop in
/// [`GpuLevel::create`] for what this set is used to skip.)
fn texture_indices_sampled_by_draws(draws: &[PreparedDraw]) -> std::collections::HashSet<usize> {
    draws
        .iter()
        .flat_map(|draw| {
            draw.stages.iter().filter_map(|stage| match stage.source {
                StageSource::Texture(index) => Some(index),
                StageSource::Lightmap => None,
            })
        })
        .collect()
}

/// Task B6: the transparent (back-to-front) bucket is a real alpha blend on ANY of the draw's
/// stages, or an explicit `surfaceparam trans`; [`BlendMode::ModulateOpaqueFallback`] renders opaque
/// this milestone and does not by itself move a draw into the transparent bucket. A multi-stage
/// draw whose first stage is opaque but a LATER stage blends (e.g. the dominant folded-adjacent
/// pattern, base + lightmap) still needs back-to-front placement: it draws its own opaque base as
/// part of the same draw, immediately followed by its blended stage(s).
fn draw_is_transparent(state: &MaterialState, stages: &[PreparedStage]) -> bool {
    state.trans
        || stages
            .iter()
            .any(|stage| matches!(stage.blend, BlendMode::Blend { .. }))
}

/// ⭐ Волна 4 (баг 18, lift): что для ТРАССЕРОВ лучей «прозрачно». Отличается от
/// [`draw_is_transparent`] (он про порядок отрисовки) одним случаем: мультипасс-модуляция
/// `DstColor×SrcColor` — это НЕПРОЗРАЧНАЯ геометрия с добивочными проходами (умножение на
/// уже нарисованный кадр: свет/детализация, `general_multipass`), а не альфа-смесь. Раньше
/// такие дроу целиком выпадали из трасс (`opaque_triangles`), и улица верхнего города lift
/// исчезала из gameplay-трейса: 1272 из 1276 вертикальных лучей над ходовыми гексами
/// ловили Miss, клики по земле умирали. Рендер (4545/5038) продолжает сортировать такие
/// дроу прозрачной очередью — трогаем только трассеры.
fn trace_blocks(state: &MaterialState, stages: &[PreparedStage]) -> bool {
    !state.trans
        && stages.iter().any(|stage| match &stage.blend {
            BlendMode::Opaque => true,
            // Модуляция умножением — под проходом сплошная геометрия.
            BlendMode::Blend {
                source: BlendFactor::DstColor,
                ..
            }
            | BlendMode::ModulateOpaqueFallback { .. } => true,
            // Альфа-смесь — настоящая прозрачность (стекло и прочее).
            BlendMode::Blend { .. } => false,
        })
}

fn wgpu_blend_factor(factor: BlendFactor) -> wgpu::BlendFactor {
    match factor {
        BlendFactor::One => wgpu::BlendFactor::One,
        BlendFactor::Zero => wgpu::BlendFactor::Zero,
        BlendFactor::SrcColor => wgpu::BlendFactor::Src,
        BlendFactor::InvSrcColor => wgpu::BlendFactor::OneMinusSrc,
        BlendFactor::SrcAlpha => wgpu::BlendFactor::SrcAlpha,
        BlendFactor::InvSrcAlpha => wgpu::BlendFactor::OneMinusSrcAlpha,
        BlendFactor::DstColor => wgpu::BlendFactor::Dst,
        BlendFactor::InvDstColor => wgpu::BlendFactor::OneMinusDst,
    }
}

/// Observable IDs used by the hermetic recreation smoke test.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuStats {
    pub buffers_generation: u64,
    pub textures_generation: u64,
    pub depth_generation: u64,
    /// Counts whole-cache invalidations (surface format changes), not individual pipelines --
    /// mirrors the pre-M2.2 single-slot semantics this stat had before the cache existed.
    pub pipeline_generation: u64,
    /// Distinct `(shader, blend, cull, front_face, depth_write, depth_compare)` main-pass
    /// permutations currently built for this level (Task B5). Recon `SHADER-RENDER-STATE.md`
    /// predicts well under a dozen for the pre-M2.5 single-stage model; M2.5 multipass grows this
    /// modestly since each stage of a general draw is its own permutation, and M2.7 item 1 grows it
    /// again by up to 2x for levels with both `FrontFacePolarity::MatchesBasis` and `::Reversed`
    /// placed-object materials (a real map need not hit that worst case -- see the M2.7 report for
    /// the measured corpus count). Does not include the one small present/blit pipeline (design
    /// doc's blending-space decision), which is keyed only by `frame.format` and is not a
    /// per-material permutation.
    pub live_pipelines: u64,
}

/// Device-owned resources for one immutable [`PreparedLevel`].
pub struct GpuLevel {
    /// The caller's real surface format, tracked only to know when the present/blit pipeline
    /// (design doc's blending-space decision) needs rebuilding. The main per-material/per-stage
    /// pipelines target the constant [`LEVEL_COLOR_FORMAT`] and never depend on this.
    format: wgpu::TextureFormat,
    depth_size: (u32, u32),
    depth: Depth,
    /// The level's own intermediate render target, always [`LEVEL_COLOR_FORMAT`] regardless of
    /// `format`. Resized alongside `depth`.
    color: ColorTarget,
    color_sampler: wgpu::Sampler,
    /// Keyed by per-stage render state (Task B5/M2.5 §2). Built once at `create()` time and never
    /// rebuilt afterward: every key's target format ([`LEVEL_COLOR_FORMAT`]) and depth format
    /// (`Depth32Float`) are both constants, independent of the caller's surface format. The
    /// compiled shader modules and pipeline layout that produced these pipelines are therefore not
    /// kept around as fields -- each `wgpu::RenderPipeline` retains what it needs internally.
    pipelines: HashMap<PipelineKey, wgpu::RenderPipeline>,
    /// Whether the level has a lightmap atlas; recreating on a format change must preserve it.
    lightmapped: bool,
    _lightmap: Option<wgpu::Texture>,
    camera_buffer: wgpu::Buffer,
    camera_bind_group: wgpu::BindGroup,
    draws: Vec<GpuDraw>,
    textures: Vec<GpuTexture>,
    /// The lowest [`Floor::Numbered`] value present in the level, if any (M2.4). This is what
    /// [`FloorVisibility::GroundOnly`] keeps: precomputed once here rather than every frame,
    /// because the draw set (and therefore the floor tags) never changes for a live [`GpuLevel`].
    ground_floor: Option<u32>,
    /// The final full-screen resolve from [`Self::color`] into the caller's real `frame.color`
    /// (design doc's blending-space decision). Rebuilt only when `format` changes.
    blit_shader: wgpu::ShaderModule,
    blit_bind_group_layout: wgpu::BindGroupLayout,
    blit_pipeline_layout: wgpu::PipelineLayout,
    blit_pipeline: wgpu::RenderPipeline,
    blit_uniform: wgpu::Buffer,
    blit_bind_group: wgpu::BindGroup,
    stats: GpuStats,
    prepared_draws: Arc<[PreparedDraw]>,
    prepared_textures: Arc<[DecodedTexture]>,
    prepared_texture_keys: Arc<[String]>,
    prepared_bounds: Obb3,
    /// Read once from the environment at `create()` (a diagnostic, so it never changes mid-level).
    debug_lightmap: LightmapDebug,
    /// The level's halo sprites, rebuilt every frame and drawn after everything else. `None` when
    /// the level places no halo (10 of the 32 shipped maps).
    halo_pass: Option<HaloPass>,
    /// Identity check for [`PreparedLevel::halos`], alongside the other prepared-snapshot guards.
    prepared_halos: Arc<[HaloInstance]>,
    /// The level's particle systems. Unlike every other pass this one owns MUTABLE state -- its own
    /// clone of the prepared level's systems, advanced once per frame -- because
    /// [`PreparedLevel`] is an immutable snapshot that several `GpuLevel`s may share.
    /// `None` when the level places no particles (most of the 32 shipped maps).
    particle_pass: Option<ParticlePass>,
    /// Identity check for [`PreparedLevel::particles`], as for halos above.
    prepared_particles: Arc<[PlacedParticles]>,
    /// Блок D: проход СОБЫТИЙНЫХ эффектов — своих систем не имеет, рисует только то, что
    /// [`Self::set_event_effect_sprites`] положил на этот кадр. `None`, когда у уровня не
    /// разрешилось ни одного материала таблицы эффектов.
    event_particle_pass: Option<ParticlePass>,
    /// Имя материала (колонка 4 `3DEffects.txt`) → индекс его группы в [`Self::event_particle_pass`].
    event_material_index: BTreeMap<String, usize>,
    /// The level's whole population (M4.6). Like [`Self::particle_pass`] this owns mutable
    /// per-frame state (every body's sampled/blended pose and deformed mesh), advanced once per
    /// frame from the same `clock_seconds` as everything else. `None` when
    /// [`PreparedLevel::characters`] is empty.
    character_pass: Option<SkinPass>,
    /// Identity check for [`PreparedLevel::character_kinds`], as for halos/particles above.
    prepared_character_kinds: Arc<[CharacterKind]>,
    /// Identity check for [`PreparedLevel::characters`], as for halos/particles above.
    prepared_characters: Arc<[PlacedCharacterInstance]>,
    /// The level's population's shadows (`level/shadow_pass.rs`), drawn after every character and
    /// before halos (that module's own doc). `None` when the level places no characters, or its
    /// shadow material did not resolve -- the population then simply renders with no shadows.
    shadow_pass: Option<ShadowPass>,
    /// Identity check for [`PreparedLevel::shadow_material`], as for halos/particles/characters
    /// above -- `Arc::ptr_eq` when both sides carry one, otherwise a plain `is_none()` match.
    prepared_shadow_material: Option<Arc<ShadowMaterial>>,
    /// M5.3: the tactical hex overlay (`level/grid_pass.rs`). `None` when
    /// [`PreparedLevel::grid_materials`] resolved no layer at all. Unlike halos/particles/the
    /// population, this pass carries no PLACEMENT data from [`PreparedLevel`] -- its per-frame hex
    /// lists are pushed from OUTSIDE `render` (in practice by `crate::level::scene::GameScene`, via
    /// [`Self::set_grid_overlay`]) since which hexes are highlighted is live gameplay state no
    /// [`PreparedLevel`] snapshot could see.
    grid_pass: Option<GridPass>,
    /// Identity check for [`PreparedLevel::grid_materials`], as for halos/particles/characters
    /// above -- by `Arc::ptr_eq`.
    prepared_grid_materials: Arc<GridMaterials>,
    /// The overlay content [`Self::set_grid_overlay`] most recently received but [`Self::render`]
    /// has not yet uploaded -- consumed (and cleared) at the START of the next `render` call, the
    /// same "caller sets, `render` uploads using `frame.device`/`frame.queue`" contract
    /// [`SkinPass::update`]/[`ShadowPass::update`] already follow for the population/shadows. This
    /// is what lets [`Self::set_grid_overlay`] take only `layers` -- no `device`/`queue` -- while
    /// still uploading through the real GPU handles `render`'s own [`skin_ui::scene::GpuFrame`]
    /// carries.
    pending_grid_overlay: Option<GridOverlayLayers>,
    /// ⭐ KDR-147/TD-H03: содержимое [`Self::set_visibility_contours`], ожидающее следующего
    /// [`Self::render`] — тот же контракт «вызывающий кладёт, `render` заливает», что у
    /// [`Self::pending_grid_overlay`] выше. Отдельный канал, потому что конусы меняются
    /// независимо от слоёв гексов (у тех свой кэш-ключ в сцене).
    pending_visibility_contours: Option<Vec<ContourStroke>>,
    /// M8.4: the screen-space interface overlay -- widget pictures AND text, in one pass so their
    /// z-order is the widget tree's. Built on the first [`Self::render`], since it needs nothing
    /// but the frame's colour format. Kept beside the level's passes rather than inside
    /// [`PreparedLevel`] because interface art is not level data -- `SurfaceMgr`/`FontMgr` are
    /// process-wide singletons in the original (`dword_70EAA8`/`dword_70E848`) and the same files
    /// serve every map.
    ui_pass: Option<super::ui_pass::UiPass>,
    /// What [`Self::set_ui`] queued for the next [`Self::render`] -- same "caller sets, `render`
    /// uploads" contract as [`Self::pending_grid_overlay`].
    pending_ui: super::ui::UiFrame,
    /// M8 block 9: what [`Self::set_curtain`] queued -- the `Clear` of `sub_474CC0`.
    pending_curtain: bool,
    /// M5.5b: `(character index, position, facing_degrees)` triples [`Self::set_character_transform_override`]
    /// queued but [`Self::render`] has not yet applied -- same "caller sets, `render` applies using
    /// the real GPU handles it already has in scope" contract as [`Self::pending_grid_overlay`].
    /// Several entries for the SAME index before the next `render` all apply, in order (harmless:
    /// only the last one for a given index has any visible effect) -- in practice
    /// `crate::level::scene::GameScene` only ever queues one entry per frame (at most one body
    /// walks at a time, that scene's own `ActiveMovement` doc).
    pending_character_overrides: Vec<(usize, Vec3, f32)>,
    /// ⭐ KDR-97: `(индекс дроу, матрица)` пары [`Self::set_draw_model_override`],
    /// поставленные в очередь до следующего [`Self::render`] — тот же контракт «вызывающий
    /// кладёт, `render` заливает», что у [`Self::pending_character_overrides`].
    pending_draw_model_overrides: Vec<(usize, [f32; 16])>,
    /// ⭐ KDR-97: приживлённые оверрайды матриц дроу (из [`Self::pending_draw_model_overrides`],
    /// слитых на входе [`Self::render`]). Живут до пересоздания [`GpuLevel`]; сцена пушит
    /// анимируемые детали КАЖДЫЙ кадр, так что после пересборки карта восстанавливается
    /// сама, как и персонажные пуши.
    draw_model_overrides: BTreeMap<usize, [f32; 16]>,
    /// ⭐ KDR-100: `set_scattered_items` положил, [`Self::render`] зальёт в [`SkinPass`] — тот
    /// же контракт «вызывающий кладёт, `render` заливает», что у дверей и подсветки. Виды
    /// едут `Arc`'ами (клонирование дёшево, ресурсы строит только [`SkinPass`]), список —
    /// КАЖДЫЙ кадр: содержимое `[GameScene::world_drops]` — живое состояние игры, слепок
    /// загрузки его не видит.
    pending_scattered_items: Option<(Vec<Arc<ScatteredItemKind>>, Vec<ScatteredItemDraw>)>,
    /// M5.5c: `(character index, action)` pairs [`Self::set_character_action_override`] queued but
    /// [`Self::render`] has not yet applied -- same "caller sets, `render` applies" contract as
    /// [`Self::pending_character_overrides`]. Unlike a transform override (which stays applied
    /// forever once pushed, `SkinPass::set_transform`'s own doc), an action override that is never
    /// followed by another one does NOT keep re-asserting itself: `SkinPass::set_character_action`
    /// is a single "switch now" request, not a per-frame pin, so `crate::level::scene::GameScene`
    /// must push a fresh entry every frame a body is meant to stay in `Action::Walk`/`Action::Turn`
    /// (in practice: only once per actual switch, since a repeated same-action request is a no-op,
    /// `idle::should_restart`'s own doc) and exactly once more, to `Action::Stay`, the instant it
    /// stops -- see `crate::level::scene::GameScene::active_movement_action`/
    /// `take_stopped_movement_action`'s own docs for how that scene drives this.
    pending_character_action_overrides: Vec<(usize, Action)>,
    /// ⭐ KDR-41: те же заказы смены действия, но С ВЫБРАННЫМ на стороне логики вариантом клипа —
    /// сущности `+0x160` оригинала. Смерть — единственный живой писатель (пуш из
    /// [`crate::level::scene::GameScene::lay_corpse`]); тот же номер доезжает и до пересборки, так
    /// что труп играет один и тот же клип смерти через любое число пересборок.
    pending_character_action_clip_overrides: Vec<(usize, Action, Option<usize>)>,
    /// ⭐ `R4d`: `(номер рисуемого тела, строка, с какого показания часов, вариант клипа)` —
    /// [`Self::restore_character_action_override`] в очереди. Применяется в [`Self::render`] ПЕРЕД
    /// [`Self::pending_character_action_overrides`], потому что это восстановление ПРОШЛОГО
    /// состояния, а заказ того же кадра обязан лечь поверх него. Вариант (`None` у живых тел,
    /// `Some` у трупа) — KDR-41.
    pending_character_action_restores: Vec<(usize, Action, f32, Option<usize>)>,
    /// M5.9: `(character index, that stance's clip pools)` pairs
    /// [`Self::set_character_stance_pools_override`] queued but [`Self::render`] has not yet
    /// applied — same "caller sets, `render` applies" contract as
    /// [`Self::pending_character_action_overrides`]. Like an action override and unlike a transform
    /// override, this is a single "switch now" request rather than a per-frame pin: the pools stay
    /// swapped on the instance until something swaps them again, so
    /// `crate::level::scene::GameScene` pushes exactly one entry per actual stance change, not one
    /// per frame.
    pending_character_stance_pools: Vec<(usize, StancePools)>,
    /// ⭐ 2026-08-14 (round 3): `(character index, the kind to hold)` pairs
    /// [`Self::set_character_held_kind_override`] queued but [`Self::render`] has not yet applied —
    /// same "caller sets, `render` applies" contract as [`Self::pending_character_stance_pools`],
    /// and the same "one entry per actual change, not one per frame" shape (the scene diffs against
    /// what it last pushed; `SkinPass::set_held_kind` refuses a no-op on its own side too).
    pending_character_held_kinds: Vec<(usize, Option<usize>)>,
    /// ⭐⭐ Тело, которое НЕ рисуется, потому что из его глаз сейчас смотрят — ≙ `sub_445B70`,
    /// чьё тело целиком: «режим камеры `2` И модель равна `dword_70E844`». Проверка стоит в шаге
    /// отрисовки модели `sub_443EA0` и снимает вместе с телом и предмет в его руке.
    ///
    /// ⛔ Индекс здесь — **РИСУЕМОГО** тела, как и у всех соседних пушей. До 2026-08-20 сюда шёл
    /// `Camera::attached_body`, то есть индекс РАЗМЕЩЕНИЯ, и на карте, где рисуются не все тела
    /// (`china_town`: `71` против `68`), пропадал кто-то посторонний, а тот, из чьих глаз смотрят,
    /// оставался на экране — владелец видел изнутри собственную голову. Реестр `REGLAMENT` §6,
    /// дефект того же класса, что и «пуш ушёл по индексу `70`, которого в списке рисуемых нет».
    hidden_character: Option<usize>,
    /// ⭐ п.32 аудита (туман войны): РИСУЕМЫЕ тела, которых сторона игрока ещё ни разу не видела
    /// на этой карте, — их кадр не рисует ни в проходе тел, ни в тенях. Ставит сцена КАЖДЫЙ кадр
    /// ([`Self::set_unseen_characters`]), как и все «содержимое кадра»-пуши; список читается в
    /// [`Self::render`] на месте, отдельного pending-а ему не нужно — сравнивать не с чем, состав
    /// множества меняется только событиями видимости.
    unseen_characters: std::collections::HashSet<usize>,
}

/// Whether two [`PreparedLevel::shadow_material`] snapshots are the SAME one, by identity
/// (`Arc::ptr_eq`) rather than by value -- matching every other prepared-snapshot guard in
/// [`GpuLevel::render`], which exists to catch a caller swapping in a whole different
/// [`PreparedLevel`] without recreating the [`GpuLevel`], not to detect two structurally-equal but
/// separately-allocated materials.
fn same_shadow_material(a: Option<&Arc<ShadowMaterial>>, b: Option<&Arc<ShadowMaterial>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    }
}

/// One [`GridPassSetup`] slot from a resolved [`GridLayerMaterial`], or `None` when that layer's
/// material never resolved -- a plain function rather than a closure so its output can genuinely
/// borrow `material`'s own lifetime (a closure's inferred return type cannot express that).
fn grid_layer_setup<'a>(
    material: &'a Option<GridLayerMaterial>,
    name: &'a str,
) -> Option<GridLayerSetup<'a>> {
    material.as_ref().map(|material| GridLayerSetup {
        name,
        texture: &material.texture,
        blend: blend_state(pipeline_blend(material.blend)),
        // Every shipped layer's UV scale is `super::grid_pass::UV_SCALE` (`1.0`) -- the original's
        // own per-layer struct carries this as a field, not a shared constant, so this port
        // threads it the same way rather than hardcoding it inside `GridLayer`.
        uv_scale: super::grid_pass::UV_SCALE,
    })
}

/// One of the three groups [`GpuLevel::render`]'s main pass submits, in [`SUBMISSION_ORDER`]. Exists
/// (M4.7 review) so the population-between-the-buckets rule (module doc on `SUBMISSION_ORDER`'s own
/// use site) is a plain data fact a test can assert directly, rather than only visible by reading
/// past a live pixel capture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SubmissionGroup {
    /// The opaque bucket (`GpuLevel::draw_order`'s first list): ordinary depth-writing level
    /// geometry, in material-grouped order.
    Opaque,
    /// The level's whole population (`SkinPass::draw`) and its shadows (`ShadowPass::draw`) --
    /// both ordinary depth-writing/depth-tested-not-written geometry, same as opaque draws for
    /// blending purposes.
    Population,
    /// The transparent bucket (`GpuLevel::draw_order`'s second list), sorted back-to-front.
    Transparent,
}

/// The fixed order [`GpuLevel::render`]'s main pass submits [`SubmissionGroup`]s in: the population
/// must already be in the depth buffer before the transparent bucket's blended fragments decide
/// what shows through them (a body seen through a window must render dimmed/tinted behind the
/// glass, not popped in front of it -- `oracle/KNOWN_DIVERGENCES.md`'s M4.6 entry, the regression
/// this fixes). `render` iterates this constant directly rather than three separate inline blocks,
/// so reordering it here is the same code change as reordering the real submission.
const SUBMISSION_ORDER: [SubmissionGroup; 3] = [
    SubmissionGroup::Opaque,
    SubmissionGroup::Population,
    SubmissionGroup::Transparent,
];

impl GpuLevel {
    pub fn create(frame: &GpuFrame<'_>, prepared: &PreparedLevel) -> Result<Self, GpuError> {
        let limits = frame.device.limits();
        validate_gpu_requirements(prepared, frame.width, frame.height, &limits)?;
        let lightmapped = prepared.lightmap.is_some();
        let layouts = Layouts::new(frame.device, lightmapped);
        let texture_shader = create_shader_module(frame.device, "base_texture.wgsl");
        let folded_lightmap_shader =
            lightmapped.then(|| create_shader_module(frame.device, "lightmap.wgsl"));
        let stage_lightmap_shader =
            lightmapped.then(|| create_shader_module(frame.device, "stage_lightmap.wgsl"));
        // Compiled unconditionally: a `tcGen reflection` material is not gated on the level having
        // a lightmap atlas (Task 6/§5).
        let reflection_shader = create_shader_module(frame.device, "reflection.wgsl");
        let pipeline_layout = create_pipeline_layout(frame.device, &layouts);
        let shaders = Shaders {
            texture: &texture_shader,
            folded_lightmap: folded_lightmap_shader.as_ref(),
            stage_lightmap: stage_lightmap_shader.as_ref(),
            reflection: &reflection_shader,
        };
        let keys: Vec<PipelineKey> = prepared
            .draws
            .iter()
            .flat_map(|draw| {
                let cull = effective_cull(draw.state.cull, draw.floor, draw.polarity);
                let front_face = effective_front_face(draw.floor, draw.polarity);
                draw.stages.iter().map(move |stage| {
                    pipeline_key_for_stage(
                        stage,
                        draw.folds_lightmap,
                        lightmapped,
                        cull,
                        front_face,
                        draw.floor,
                    )
                })
            })
            .collect();
        let pipelines = build_pipelines(frame.device, &pipeline_layout, &shaders, keys);
        let depth = create_depth(frame.device, frame.width, frame.height, &limits)?;
        let color = create_color_target(frame.device, frame.width, frame.height, &limits)?;
        let color_sampler = frame.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("level present sampler"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        // M2.7 item 2: trilinear (linear mag/min, linear between mip levels) -- unlike the
        // pre-M2.7 point-sampled default, this now actually matters once a base texture can carry
        // more than one mip level. Nothing here gates on whether THIS PARTICULAR level's textures
        // ended up with more than one level; a single-level texture (`nomipmap`, or a base with no
        // mips at all) samples its one level identically whether the descriptor says
        // `mipmap_filter: Linear` or not, so one sampler pair covers both cases.
        let sampler = frame.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("level repeat sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        // Design doc §4: the same texture, addressed with the clamp-to-edge sampler instead of
        // repeat, for `clampmap` stages -- a bind-group choice, not a pipeline permutation.
        let clamp_sampler = frame.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("level clamp sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        // The atlas is one packed sheet of per-surface patches, so it must clamp rather than
        // repeat (a wrapped sample would bleed in an unrelated patch) and filter linearly, since
        // its texels are far larger on screen than a base texture's.
        let lightmap_sampler = frame.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("level lightmap sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let lightmap_texture = prepared
            .lightmap
            .as_ref()
            .map(|atlas| create_plain_texture(frame.device, frame.queue, atlas, &limits))
            .transpose()?;
        let lightmap_view = lightmap_texture
            .as_ref()
            .map(|texture| texture.create_view(&Default::default()));
        let lightmap_binding = lightmap_view.as_ref().map(|view| LightmapBinding {
            view,
            sampler: &lightmap_sampler,
        });
        // M2.7 item 2: per-texture `nomipmap` resolution, merged across every stage of every draw
        // that samples it. "Any consumer says `nomipmap`" wins over "some other consumer of the
        // same texture doesn't": generating a mip chain the original wouldn't have built is a
        // bigger deviation than declining to generate one an ordinary user of the same texture
        // would have been happy to receive anyway. In practice this merge almost never has more
        // than one voter -- `SHADER-CORPUS-CENSUS.md` counts only 40 `nomipmap` occurrences across
        // the whole 3603-definition corpus.
        let no_mipmap_by_texture =
            texture_no_mipmap_flags(&prepared.draws, prepared.textures.len());
        // M4.7 review (`oracle/KNOWN_DIVERGENCES.md`'s M4.6 entry previously claimed a character
        // texture is "never uploaded twice either" -- measured false on `h_house`: 34 of its 121
        // pooled textures are sampled by NO `PreparedDraw` at all, only by
        // `crate::level::skin_pass::SkinPass`'s own separate per-`(kind, piece)` upload, so building
        // a full mip-chained GPU texture and two bind groups for them here was a second, never-
        // sampled residency of the same bytes -- ~62.1 MB of it on that one map). Those indices
        // still need a slot (`self.textures[stage.texture]` in `draw_one` indexes this `Vec`
        // parallel to `prepared.textures`), but a slot no draw will ever look up costs nothing to
        // fill with the tiny checkerboard placeholder instead of the real (possibly large,
        // possibly mip-chained) decoded bytes.
        let sampled_by_draws = texture_indices_sampled_by_draws(&prepared.draws);
        let placeholder = DecodedTexture::checkerboard();
        let textures = prepared
            .textures
            .iter()
            .enumerate()
            .map(|(index, texture)| {
                let (key, texture, no_mipmap) = if sampled_by_draws.contains(&index) {
                    (
                        &*prepared.texture_keys[index],
                        texture,
                        no_mipmap_by_texture[index],
                    )
                } else {
                    ("__kdr_character_only__", &placeholder, true)
                };
                create_texture(
                    frame.device,
                    frame.queue,
                    key,
                    texture,
                    no_mipmap,
                    &sampler,
                    &clamp_sampler,
                    &layouts.texture,
                    &limits,
                    lightmap_binding.as_ref(),
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        let camera_buffer = frame
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("level camera"),
                contents: bytemuck::bytes_of(&CameraUniform::zeroed()),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            });
        let camera_bind_group = frame.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("level camera"),
            layout: &layouts.camera,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: camera_buffer.as_entire_binding(),
            }],
        });
        let draws = prepared
            .draws
            .iter()
            .map(|draw| create_draw(frame.device, draw, &layouts.draw, &limits, lightmapped))
            .collect::<Result<Vec<_>, _>>()?;
        let live_pipelines = pipelines.len() as u64;
        let ground_floor = prepared
            .draws
            .iter()
            .filter_map(|draw| match draw.floor {
                Floor::Numbered(number) => Some(number),
                Floor::Unassigned | Floor::Sky => None,
            })
            .min();
        let blit_shader = frame
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("level present blit"),
                source: wgpu::ShaderSource::Wgsl(include_str!("present_blit.wgsl").into()),
            });
        let blit_bind_group_layout =
            frame
                .device
                .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("level present blit layout"),
                    entries: &[
                        texture_entry(0),
                        sampler_entry(1),
                        uniform_entry(2, wgpu::ShaderStages::FRAGMENT),
                    ],
                });
        let blit_pipeline_layout =
            frame
                .device
                .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("level present blit"),
                    bind_group_layouts: &[&blit_bind_group_layout],
                    push_constant_ranges: &[],
                });
        let blit_pipeline = create_blit_pipeline(
            frame.device,
            frame.format,
            &blit_shader,
            &blit_pipeline_layout,
        );
        let blit_uniform = frame
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("level present blit uniform"),
                contents: bytemuck::bytes_of(&BlitUniform::zeroed()),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            });
        let blit_bind_group = create_blit_bind_group(
            frame.device,
            &color.view,
            &color_sampler,
            &blit_uniform,
            &blit_bind_group_layout,
        );
        // Built only when the level actually placed halos AND its material resolved: a level whose
        // effect table or sprite texture is missing renders exactly as it did before, without one.
        let halo_pass = match (prepared.halos.is_empty(), prepared.halo_material.as_ref()) {
            (false, Some(material)) => Some(HaloPass::create(
                frame.device,
                frame.queue,
                HaloPassSetup {
                    camera_layout: &layouts.camera,
                    color_format: LEVEL_COLOR_FORMAT,
                    depth_format: wgpu::TextureFormat::Depth32Float,
                    texture: &material.texture,
                    blend: blend_state(pipeline_blend(material.blend)),
                },
                prepared.halos.to_vec(),
                occlusion_geometry(prepared),
            )),
            _ => None,
        };
        // Same rule as halos: built only when the level placed systems AND their materials
        // resolved. The blend of each material goes through the shared `blend_state`, so a
        // particle material's `blendfunc` is read exactly the way a level stage's is.
        let particle_pass = (!prepared.particles.is_empty()).then(|| {
            let materials: Vec<ParticleMaterialSetup<'_>> = prepared
                .particle_materials
                .iter()
                .map(|material| ParticleMaterialSetup {
                    name: &material.name,
                    texture: &material.texture,
                    blend: blend_state(pipeline_blend(material.blend)),
                    alpha_test: material.alpha_test,
                })
                .collect();
            ParticlePass::create(
                frame.device,
                frame.queue,
                ParticlePassSetup {
                    camera_layout: &layouts.camera,
                    color_format: LEVEL_COLOR_FORMAT,
                    depth_format: wgpu::TextureFormat::Depth32Float,
                    materials: &materials,
                    // The placed systems' buffers stay exactly as static as they were.
                    dynamic_reserve: 0,
                },
                prepared
                    .particles
                    .iter()
                    .map(|placed| ParticleSimulation {
                        system: placed.system.clone(),
                        material: placed.material,
                    })
                    .collect(),
            )
        });
        // Блок D: второй партикль-проход, у которого НЕТ ни одной своей системы — только
        // зарезервированный пул под событийные эффекты. Отдельный проход, а не расширение
        // предыдущего: у того состав материалов диктует карта, а этот обязан уметь нарисовать
        // любой материал таблицы, даже когда карта не разместила ни одного партикля (в шипнутом
        // корпусе это 21 карта из 32).
        let event_particle_pass = (!prepared.event_particle_materials.is_empty()).then(|| {
            let materials: Vec<ParticleMaterialSetup<'_>> = prepared
                .event_particle_materials
                .iter()
                .map(|material| ParticleMaterialSetup {
                    name: &material.name,
                    texture: &material.texture,
                    blend: blend_state(pipeline_blend(material.blend)),
                    alpha_test: material.alpha_test,
                })
                .collect();
            ParticlePass::create(
                frame.device,
                frame.queue,
                ParticlePassSetup {
                    camera_layout: &layouts.camera,
                    color_format: LEVEL_COLOR_FORMAT,
                    depth_format: wgpu::TextureFormat::Depth32Float,
                    materials: &materials,
                    dynamic_reserve: EVENT_SPRITE_RESERVE,
                },
                Vec::new(),
            )
        });
        // Имя материала -> индекс его группы в проходе выше. Менеджер эффектов знает про материал
        // только его имя из колонки 4 `3DEffects.txt`, а проход адресуется индексом.
        let event_material_index: BTreeMap<String, usize> = prepared
            .event_particle_materials
            .iter()
            .enumerate()
            .map(|(index, material)| (material.name.clone(), index))
            .collect();
        // Same rule as halos/particles: built only when the level actually placed a population.
        // Each kind's material list is parallel to its own mesh's pieces, and every character's
        // `kind`/`clip_pool` are validated in range/non-empty -- all checked by
        // `PreparedLevel::validate` before a `GpuLevel` is ever created from it. `SkinPass::create`
        // itself does the kind-level dedup (one pipeline/bind-group/index-buffer per kind, not per
        // body) described in `oracle/KNOWN_DIVERGENCES.md`'s M4.6 entry.
        let character_pass = (!prepared.characters.is_empty()).then(|| {
            let kinds: Vec<SkinKindSetup<'_>> = prepared
                .character_kinds
                .iter()
                .map(|kind| {
                    let materials: Vec<SkinMaterialSetup<'_>> = kind
                        .mesh
                        .pieces()
                        .iter()
                        .zip(kind.materials.iter())
                        .map(|(piece, material)| SkinMaterialSetup {
                            name: &piece.material,
                            texture: &prepared.textures[material.texture],
                            blend: material.blend,
                            alpha_test: material.alpha_test,
                        })
                        .collect();
                    SkinKindSetup {
                        mesh: Arc::clone(&kind.mesh),
                        materials,
                    }
                })
                .collect();
            let instances: Vec<IdleInstanceSetup> = prepared
                .characters
                .iter()
                .map(|character| IdleInstanceSetup {
                    base: SkinInstanceSetup {
                        kind: character.kind,
                        clip_pool: Arc::clone(&character.clip_pool),
                        position: character.position,
                        facing_degrees: character.facing_degrees,
                        rng_seed: character.rng_seed,
                    },
                    lazy_pool: Arc::clone(&character.lazy_clip_pool),
                    walk_pool: Arc::clone(&character.walk_clip_pool),
                    run_pool: Arc::clone(&character.run_clip_pool),
                    turn_pool: Arc::clone(&character.turn_clip_pool),
                    shoot_pool: Arc::clone(&character.shoot_clip_pool),
                    shoot_recoil_pool: Arc::clone(&character.shoot_recoil_clip_pool),
                    hurt_pool: Arc::clone(&character.hurt_clip_pool),
                    fall_pool: Arc::clone(&character.fall_clip_pool),
                    death_pool: Arc::clone(&character.death_clip_pool),
                    held_kind: character.held_kind,
                })
                .collect();
            SkinPass::create_with_idle_pools(
                frame.device,
                frame.queue,
                SkinPassSetup {
                    camera_layout: &layouts.camera,
                    color_format: LEVEL_COLOR_FORMAT,
                    depth_format: wgpu::TextureFormat::Depth32Float,
                },
                kinds,
                instances,
            )
        });
        // Same rule as halos/particles/the character pass itself: built only when the level placed
        // a population AND its shadow material resolved. `ground_positions` is every character's
        // OWN placement (`PlacedCharacterInstance::position`, already established to be exactly the
        // owner's feet height in world space -- `skin_pass.rs`'s own module doc), in the SAME order
        // `character_pass` above indexes its instances, since `ShadowPass::update` reads the
        // deformed vertices back out of that same [`SkinPass`] by index (`level/shadow_pass.rs`'s
        // own doc on `Self::update`).
        let shadow_pass = match (
            prepared.characters.is_empty(),
            prepared.shadow_material.as_ref(),
        ) {
            (false, Some(material)) => Some(ShadowPass::create(
                frame.device,
                frame.queue,
                ShadowPassSetup {
                    camera_layout: &layouts.camera,
                    color_format: LEVEL_COLOR_FORMAT,
                    depth_format: wgpu::TextureFormat::Depth32Float,
                    blend: blend_state(pipeline_blend(material.blend)),
                },
                prepared
                    .characters
                    .iter()
                    .map(|character| character.position)
                    .collect(),
                material.shadow_rate,
            )),
            _ => None,
        };
        // M5.3: built whenever ANY of the four layers resolved a material -- a layer whose own
        // material stayed `None` (missing shader definition, undecodable texture) simply has
        // nothing [`GridPass::draw`] ever draws for it, the same tolerant per-layer contract every
        // other optional pass in this renderer has for the level as a whole.
        let grid_pass = (!prepared.grid_materials.is_empty()).then(|| {
            let mut layers: [Option<GridLayerSetup<'_>>; 5] = [None, None, None, None, None];
            for (slot, (material, name)) in prepared.grid_materials.slots().into_iter().enumerate()
            {
                layers[slot] = grid_layer_setup(material, name);
            }
            // ⭐ KDR-147/TD-H03: пятый слот — `purewhite`, материал из shaders.shader,
            // четырёхслойному соответствию `slots()` не принадлежит.
            layers[SLOT_CONTOUR] = grid_layer_setup(&prepared.grid_materials.contour, "purewhite");
            GridPass::create(
                frame.device,
                frame.queue,
                GridPassSetup {
                    camera_layout: &layouts.camera,
                    color_format: LEVEL_COLOR_FORMAT,
                    depth_format: wgpu::TextureFormat::Depth32Float,
                    layers,
                },
            )
        });
        Ok(Self {
            format: frame.format,
            depth_size: (frame.width, frame.height),
            depth,
            color,
            color_sampler,
            pipelines,
            lightmapped,
            _lightmap: lightmap_texture,
            camera_buffer,
            camera_bind_group,
            draws,
            textures,
            ground_floor,
            blit_shader,
            blit_bind_group_layout,
            blit_pipeline_layout,
            blit_pipeline,
            blit_uniform,
            blit_bind_group,
            prepared_draws: Arc::clone(&prepared.draws),
            prepared_textures: Arc::clone(&prepared.textures),
            prepared_texture_keys: Arc::clone(&prepared.texture_keys),
            prepared_bounds: prepared.bounds,
            debug_lightmap: LightmapDebug::from_env(),
            halo_pass,
            prepared_halos: Arc::clone(&prepared.halos),
            particle_pass,
            prepared_particles: Arc::clone(&prepared.particles),
            event_particle_pass,
            event_material_index,
            character_pass,
            prepared_character_kinds: Arc::clone(&prepared.character_kinds),
            prepared_characters: Arc::clone(&prepared.characters),
            shadow_pass,
            prepared_shadow_material: prepared.shadow_material.clone(),
            grid_pass,
            prepared_grid_materials: Arc::clone(&prepared.grid_materials),
            pending_grid_overlay: None,
            pending_visibility_contours: None,
            ui_pass: None,
            pending_ui: super::ui::UiFrame::default(),
            pending_curtain: false,
            pending_character_overrides: Vec::new(),
            pending_draw_model_overrides: Vec::new(),
            pending_scattered_items: None,
            draw_model_overrides: BTreeMap::new(),
            pending_character_action_overrides: Vec::new(),
            pending_character_action_clip_overrides: Vec::new(),
            pending_character_action_restores: Vec::new(),
            pending_character_stance_pools: Vec::new(),
            pending_character_held_kinds: Vec::new(),
            hidden_character: None,
            unseen_characters: std::collections::HashSet::new(),
            stats: GpuStats {
                buffers_generation: 1,
                textures_generation: 1,
                depth_generation: 1,
                pipeline_generation: 1,
                live_pipelines,
            },
        })
    }

    /// `clock_seconds` is the port's own level clock (M2.6, recon `ANIMATION-AND-COLOR.md`'s
    /// `dword_70D960`): a monotonically increasing seconds value, threaded in explicitly by the
    /// caller rather than read from a hidden global default -- this is what lets a capture/test
    /// pin animation to an exact, reproducible value (`level_capture.rs`'s two-pinned-clock
    /// captures) while `GameScene` advances its own copy once per real frame in `tick`.
    ///
    /// `gamma` is `system.video.gamma`, already clamped to `[GAMMA_MIN, GAMMA_MAX]`
    /// (`VideoConfig::gamma`) -- the present/blit pass's whole-frame tone-curve exponent (recon
    /// `LIGHTING-AND-GAMMA.md` Q2, see `present_blit.wgsl`'s file-level comment for the formula).
    /// Halos that contributed to the last rendered frame, and how many triangles their occlusion
    /// test traces against. `None` when the level has no halos.
    #[must_use]
    pub fn halo_stats(&self) -> Option<(usize, usize)> {
        self.halo_pass
            .as_ref()
            .map(|halos| (halos.visible_count(), halos.occluder_triangles()))
    }

    /// Particle systems the level placed and the sprites they produced for the last rendered frame.
    /// `None` when the level has no particles.
    #[must_use]
    pub fn particle_stats(&self) -> Option<(usize, usize)> {
        self.particle_pass
            .as_ref()
            .map(|particles| (particles.len(), particles.drawn_sprites()))
    }

    /// Блок D: сколько спрайтов СОБЫТИЙНЫХ эффектов попало в последний нарисованный кадр.
    ///
    /// ⭐ Это и есть число, которым проверяется, что выстрел или взрыв дошли до экрана: гейт на
    /// логике менеджера зелен и тогда, когда рендер её не читает. `None` — у уровня нет прохода
    /// событийных эффектов вовсе.
    #[must_use]
    pub fn event_effect_stats(&self) -> Option<usize> {
        self.event_particle_pass
            .as_ref()
            .map(ParticlePass::event_sprites)
    }

    /// Блок D: спрайты событийных эффектов на СЛЕДУЮЩИЙ кадр, по имени материала
    /// (`level::effects::EffectManager::sprites_by_material`).
    ///
    /// Тот же контракт «вызывающий кладёт, `render` заливает», что у [`Self::set_grid_overlay`]:
    /// GPU здесь не трогается (нет ни `device`, ни `queue`). Материал, которого в таблице
    /// эффектов уровня нет, молча пропускается — ровно как оригинал молча выходит на ненайденный
    /// ключ системы.
    pub fn set_event_effect_sprites(&mut self, groups: Vec<(String, Vec<ParticleSprite>)>) {
        let Some(pass) = self.event_particle_pass.as_mut() else {
            return;
        };
        let indexed = groups
            .into_iter()
            .filter_map(|(material, sprites)| {
                self.event_material_index
                    .get(&material)
                    .map(|index| (*index, sprites))
            })
            .collect();
        pass.set_event_sprites(indexed);
    }

    /// The level's population size and, summed across every body's every piece, the total vertex
    /// count and total index count (M4.6), for load-summary/test reporting the same way
    /// [`Self::halo_stats`]/[`Self::particle_stats`] report their own passes. `None` when the
    /// level placed nobody. See [`SkinPass::stats`]'s own doc for why the index count is reported
    /// separately from the vertex count.
    #[must_use]
    pub fn character_stats(&self) -> Option<(usize, usize, usize)> {
        self.character_pass.as_ref().map(SkinPass::stats)
    }

    /// A3: hands the population pass the live `game.anispeed`
    /// ([`SkinPass::set_anispeed`]'s own doc for the value's shape and its guard).
    ///
    /// The caller is `crate::level::scene::GameScene`, right after it creates this `GpuLevel`: the
    /// scene is the half that reads `system.cfg`, and this pass is the half that has to scale clip
    /// time by it, or a body's legs would run at one speed while its travel used another (the
    /// scene measures root-motion speeds with the SAME value — `movement::walking_speed`).
    ///
    /// A level that placed nobody has no pass, and then this is a no-op.
    pub fn set_anispeed(&mut self, anispeed: f32) {
        if let Some(pass) = self.character_pass.as_mut() {
            pass.set_anispeed(anispeed);
        }
    }

    /// ⭐ M8 (A): where body `index`'s named bone sits in the world after the last
    /// [`SkinPass::update`] — see [`SkinPass::character_bone_world`] for the exact matrix and for
    /// every reason it can answer `None`.
    ///
    /// This is the ONE thing the view-from-a-soldier camera needs out of the GPU side, and it is a
    /// pure read of state the population update already computed for its own vertices.
    #[must_use]
    pub fn character_bone_world(&self, index: usize, bone: &str) -> Option<glam::Mat4> {
        self.character_pass
            .as_ref()?
            .character_bone_world(index, bone)
    }

    /// ⭐ Где НАРИСОВАННОЕ тело `index` стоит прямо сейчас — [`SkinPass::character_position`].
    ///
    /// Существует для проверки того, что расхождение «логическое место против нарисованного» не
    /// вернётся: пересборка уровня строит инстансы из слепка загрузки, и сцена обязана заново
    /// сообщить рендеру живые места (`crate::level::scene::GameScene::all_body_transforms`).
    #[must_use]
    pub fn character_position(&self, index: usize) -> Option<glam::Vec3> {
        self.character_pass.as_ref()?.character_position(index)
    }

    /// How many characters have a drawn shadow (always the whole population -- `ShadowPass` does
    /// not fade or cull any of them, unlike halos). `None` when the level has no shadow pass at
    /// all (no population, or the shadow material did not resolve).
    #[must_use]
    pub fn shadow_stats(&self) -> Option<usize> {
        self.shadow_pass.as_ref().map(ShadowPass::len)
    }

    pub fn render(
        &mut self,
        frame: &mut GpuFrame<'_>,
        prepared: &PreparedLevel,
        camera: &Camera,
        floors: FloorVisibility,
        clock_seconds: f32,
        gamma: f32,
    ) -> Result<(), GpuError> {
        let limits = frame.device.limits();
        // Per-frame identity is collision-free and O(1): immutable Arc snapshots must be the same
        // allocations, and bounds is a small exact value. Full packet validation is create-time.
        validate_target_limits(frame.width, frame.height, &limits)?;
        if !Arc::ptr_eq(&self.prepared_draws, &prepared.draws)
            || !Arc::ptr_eq(&self.prepared_textures, &prepared.textures)
            || !Arc::ptr_eq(&self.prepared_texture_keys, &prepared.texture_keys)
            || self.prepared_bounds != prepared.bounds
            || self.lightmapped != prepared.lightmap.is_some()
            || !Arc::ptr_eq(&self.prepared_halos, &prepared.halos)
            || !Arc::ptr_eq(&self.prepared_particles, &prepared.particles)
            || !Arc::ptr_eq(&self.prepared_character_kinds, &prepared.character_kinds)
            || !Arc::ptr_eq(&self.prepared_characters, &prepared.characters)
            || !same_shadow_material(
                self.prepared_shadow_material.as_ref(),
                prepared.shadow_material.as_ref(),
            )
            || !Arc::ptr_eq(&self.prepared_grid_materials, &prepared.grid_materials)
        {
            return Err(GpuError::ResourceMismatch);
        }
        if self.depth_size != (frame.width, frame.height) {
            self.depth = create_depth(frame.device, frame.width, frame.height, &limits)?;
            self.color = create_color_target(frame.device, frame.width, frame.height, &limits)?;
            self.blit_bind_group = create_blit_bind_group(
                frame.device,
                &self.color.view,
                &self.color_sampler,
                &self.blit_uniform,
                &self.blit_bind_group_layout,
            );
            self.depth_size = (frame.width, frame.height);
            self.stats.depth_generation = self.stats.depth_generation.saturating_add(1);
        }
        if self.format != frame.format {
            // Only the tiny present/blit pipeline depends on the caller's real surface format; the
            // main per-material/per-stage pipelines target the constant `LEVEL_COLOR_FORMAT` and
            // never need rebuilding here (design doc's blending-space decision).
            self.blit_pipeline = create_blit_pipeline(
                frame.device,
                frame.format,
                &self.blit_shader,
                &self.blit_pipeline_layout,
            );
            self.format = frame.format;
            self.stats.pipeline_generation = self.stats.pipeline_generation.saturating_add(1);
        }
        let aspect = frame.width as f32 / frame.height as f32;
        frame.queue.write_buffer(
            &self.camera_buffer,
            0,
            bytemuck::bytes_of(&CameraUniform {
                view_projection: camera.view_projection_matrix(aspect).to_cols_array(),
                view: camera.view_matrix().to_cols_array(),
                debug_base_override: self.debug_lightmap.base_override(),
                _padding: [0.0; 3],
            }),
        );
        // Per-frame uniform rewrite: covers TWO independent reasons a stage's `DrawUniform` cannot
        // stay fixed from `create` time --
        //  1. `Floor::Sky` (`Floor::Sky`'s own doc comment): re-centered on the CURRENT camera
        //     position every frame, since the cube's local geometry is built once around the
        //     origin (`level/skybox.rs`).
        //  2. M2.6: a stage with [`PreparedStage::has_per_frame_animation`] (a wave-driven
        //     `rgbGen`/`alphaGen`, or dynamic `tcMod`) needs its `tex_transform`/`color_multiplier`
        //     re-evaluated from `clock_seconds` every frame.
        // A stage can be both at once (recon `MULTIPASS-AND-SKY.md` Q4's skybox cloud-glow layers
        // use `rgbGen wave`), so this is ONE merged loop rather than two separate ones that could
        // race to overwrite each other's write with a stale value -- every other stage's uniform
        // was written once at `create` and is intentionally left alone.
        let sky_model = Mat4::from_translation(camera.position()).to_cols_array();
        // ⭐ KDR-97: слить очередь оверрайдов матриц ДО цикла юниформ — контракт «вызывающий
        // кладёт, `render` заливает»; повторные пуши одного и того же дроу безвредны
        // (побеждает последний), и сцена пушит каждый кадр только свои анимируемые детали.
        for (draw_index, model) in self.pending_draw_model_overrides.drain(..) {
            self.draw_model_overrides.insert(draw_index, model);
        }
        for (draw_index, draw) in self.draws.iter().enumerate() {
            let prepared_draw = &prepared.draws[draw_index];
            let is_sky = draw.floor == Floor::Sky;
            // ⭐ KDR-97: оверрайд матрицы детали тоже причина писать юниформ в этом кадре.
            let overridden = self.draw_model_overrides.get(&draw_index);
            for (stage_index, stage) in draw.stages.iter().enumerate() {
                let prepared_stage = &prepared_draw.stages[stage_index];
                let animated = prepared_stage.has_per_frame_animation();
                if !is_sky && !animated && overridden.is_none() {
                    continue;
                }
                let model = if is_sky {
                    sky_model
                } else if let Some(model) = overridden {
                    *model
                } else {
                    prepared_draw.model
                };
                let (tex_transform, color_multiplier) = if animated {
                    evaluate_stage_animation(prepared_stage, clock_seconds)
                } else {
                    (IDENTITY_MAT4, [1.0, 1.0, 1.0, 1.0])
                };
                frame.queue.write_buffer(
                    &stage.uniform,
                    0,
                    bytemuck::bytes_of(&DrawUniform {
                        model,
                        uv_scale: prepared_stage.uv_scale,
                        alpha_ref: prepared_stage.alpha_test.unwrap_or(-1.0),
                        lightmap_enable: if !prepared_draw.folds_lightmap
                            || prepared_draw.state.lightmapped
                        {
                            1.0
                        } else {
                            0.0
                        },
                        tex_transform,
                        color_multiplier,
                    }),
                );
            }
        }
        // Byte-preserving resolve (design doc's blending-space decision): `frame.format.is_srgb()`
        // means the hardware auto-encodes on store, so the blit must pre-decode
        // (`gamma_to_linear`) whatever it samples from the already gamma-encoded intermediate
        // target, restoring the exact bytes; a non-sRGB `frame.format` needs no correction.
        frame.queue.write_buffer(
            &self.blit_uniform,
            0,
            bytemuck::bytes_of(&BlitUniform {
                apply_gamma_to_linear: if frame.format.is_srgb() { 1.0 } else { 0.0 },
                gamma,
                _padding: [0.0; 2],
            }),
        );
        // Both sprite passes billboard against the same two camera axes, so they are derived once.
        let camera_right = camera.right();
        let camera_up = camera_right.cross(camera.forward());
        if let Some(halos) = self.halo_pass.as_mut() {
            halos.update(
                frame.queue,
                camera.position(),
                camera_right,
                camera_up,
                clock_seconds,
            );
        }
        // Particles advance on the same level clock as material animation and halos, so a capture
        // that pins the clock gets the same particles every run.
        if let Some(particles) = self.particle_pass.as_mut() {
            particles.update(
                frame.queue,
                camera_right.into(),
                camera_up.into(),
                clock_seconds,
            );
        }
        // Блок D: тот же билборд-конвейер для событийных эффектов. Собственных систем у прохода
        // нет, поэтому `update` тут только перестраивает четырёхугольники по спрайтам, которые
        // положил `set_event_effect_sprites`, — их симуляцию двигает `EffectManager::tick`
        // в `GameScene::tick`, а не рендер.
        if let Some(events) = self.event_particle_pass.as_mut() {
            events.update(
                frame.queue,
                camera_right.into(),
                camera_up.into(),
                clock_seconds,
            );
        }
        // M5.5b: consumes whatever `Self::set_character_transform_override` queued since the last
        // `render` call, BEFORE the pose/deform update below -- `SkinPass::set_transform` only
        // touches the rigid position/rotation a deformed pose is placed at, so applying it first
        // means this same call's `update` immediately re-deforms and re-uploads the body at its new
        // spot rather than one frame late.
        if let Some(characters) = self.character_pass.as_mut() {
            for (index, position, facing_degrees) in self.pending_character_overrides.drain(..) {
                characters.set_transform(index, position, facing_degrees);
            }
        }
        // M5.9: consumes whatever `Self::set_character_stance_pools_override` queued, BEFORE the
        // action overrides below -- a stance swap changes WHICH ROW of the clip matrix every action
        // resolves against (`sub_449800`), so a body that crouches and starts walking in the same
        // frame must have its `Walk` request resolved against the crouch row, not the standing one.
        // (The reverse order also ends up correct, since a pool swap re-picks the current action
        // itself; this order is the one that matches the original's own call sequence, where
        // `sub_545FC0` runs on the click and the movement code requests its action afterwards.)
        if let Some(characters) = self.character_pass.as_mut() {
            for (index, pools) in self.pending_character_stance_pools.drain(..) {
                characters.set_character_stance_pools(index, pools, clock_seconds);
            }
        }
        // ⭐ `R4d`: сперва ВОССТАНОВЛЕНИЕ движения из записей реестра (ветка сборки уровня), и
        // только потом заказы этого кадра ниже — восстановленное состояние прошлое, заказ свежий,
        // и побеждать обязан заказ.
        if let Some(characters) = self.character_pass.as_mut() {
            for (index, action, since_clock, fixed_clip) in
                self.pending_character_action_restores.drain(..)
            {
                characters.restore_character_action(index, action, since_clock, fixed_clip);
            }
        }
        // M5.5c: consumes whatever `Self::set_character_action_override` queued since the last
        // `render` call -- same "apply before this call's own `update`" ordering as the transform
        // overrides just above, and for the same reason: `SkinPass::set_character_action` only sets
        // up WHICH clip/blend is now playing, `SkinPass::update` (right below) is what actually
        // samples/deforms/uploads it, so applying the request first means a body that just started
        // walking animates from this very frame, not one frame late. The KDR-41 queue right beside
        // it is the SAME kind of request, only with the clip variant the LOGIC side already chose
        // (the corpse's death clip): one order, one variant, through any number of rebuilds.
        if let Some(characters) = self.character_pass.as_mut() {
            for (index, action) in self.pending_character_action_overrides.drain(..) {
                characters.set_character_action(index, action, clock_seconds);
            }
            for (index, action, clip) in self.pending_character_action_clip_overrides.drain(..) {
                characters.set_character_action_clip(index, action, clock_seconds, clip);
            }
        }
        // ⭐ 2026-08-14 (round 3): whatever `Self::set_character_held_kind_override` queued -- the
        // prop in a body's right hand following its ACTIVE item (`sub_548020`). Applied here, ahead
        // of the population update below, for exactly the reason every override above is: the same
        // `update` call then places the NEW prop off this frame's own pose, rather than leaving the
        // old weapon drawn for one more frame.
        if let Some(characters) = self.character_pass.as_mut() {
            for (index, kind) in self.pending_character_held_kinds.drain(..) {
                characters.set_held_kind(frame.device, index, kind);
            }
        }
        // ⭐ KDR-100: слить очередь моделей лежащих предметов ДО обновления населения — тот же
        // контракт «вызывающий кладёт, `render` заливает», что у оверрайдов выше. Список
        // пересылается целиком каждый кадр, но `SkinPass::set_scattered_items` сам пропускает
        // кадр, в котором ничего не изменилось, так что неподвижный дроп буферов не перестаивает.
        if let Some((kinds, items)) = self.pending_scattered_items.take() {
            if let Some(characters) = self.character_pass.as_mut() {
                characters.set_scattered_items(frame.device, frame.queue, &kinds, &items);
            }
        }
        // The population (M4.6) advances on the same level clock: a pinned-clock capture gets the
        // same poses every run, the same determinism halos/particles already have.
        if let Some(characters) = self.character_pass.as_mut() {
            characters.update(frame.queue, clock_seconds);
        }
        // Shadows read back the population's JUST-updated deformed vertices (`ShadowPass::update`'s
        // own doc), so this runs after the population update above, on the same clock. `shadow_pass`
        // only ever exists alongside a `character_pass` (`Self::create`'s own gating), so this
        // pattern match is defensive rather than a real "one without the other" case.
        //
        // ⭐ п.32 (туман войны): сет невидимых приходит теням ЗДЕСЬ, до их `update` — вырожденные
        // квады строятся в нём же, и отдельного места «применить» тени не имеют.
        if let (Some(shadows), Some(characters)) =
            (self.shadow_pass.as_mut(), self.character_pass.as_ref())
        {
            shadows.set_unseen(self.unseen_characters.clone());
            shadows.update(frame.queue, characters, clock_seconds);
        }
        // M5.3: consumes whatever `Self::set_grid_overlay` queued since the last `render` call --
        // see that method's own doc for the "caller sets, `render` uploads" contract this follows.
        // `take()` so a frame with nothing new pending (the common case: `GameScene` only calls
        // `set_grid_overlay` when its own cached content actually changed) does no work here at
        // all; `GridPass::update` has its own, separate, content-equality skip on top of this for a
        // caller that pushes the SAME layers again anyway.
        if let Some(layers) = self.pending_grid_overlay.take() {
            if let Some(grid) = self.grid_pass.as_mut() {
                grid.update(frame.device, frame.queue, &layers);
            }
        }
        // ⭐ KDR-147/TD-H03: тот же контракт для пятого слота — белые контуры зон
        // видимости; содержимое меняется независимо от четырёх слоёв гексов.
        if let Some(strokes) = self.pending_visibility_contours.take() {
            if let Some(grid) = self.grid_pass.as_mut() {
                grid.update_contours(frame.device, frame.queue, &strokes);
            }
        }
        {
            let mut pass = frame
                .encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("level main pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &self.color.view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(CLEAR_COLOR),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &self.depth.view,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(1.0),
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }),
                    occlusion_query_set: None,
                    timestamp_writes: None,
                });
            pass.set_bind_group(0, &self.camera_bind_group, &[]);
            // Task B6: opaque draws first in the existing material-grouped order, then the
            // transparent bucket sorted back-to-front by distance from the camera to the draw's
            // world-space centroid, recomputed every frame since the camera moves. M2.4 filters
            // both buckets by `floors` first. M4.6: the population draws BETWEEN the two buckets,
            // not after both (`oracle/KNOWN_DIVERGENCES.md`'s M4.6 entry) -- it is ordinary opaque,
            // depth-writing geometry (a texture and nothing else, `skin_pass.rs`'s module doc), and
            // the transparent bucket's own stages never write depth, so a body standing behind a
            // transparent surface (a glass pane, e.g.) must already be in the depth buffer before
            // that surface's fragment shader decides what shows through it.
            //
            // This loop drives [`SUBMISSION_ORDER`] rather than three separate inline blocks (M4.7
            // review, mutation coverage for part 5(d) of the follow-up task): a mutation moving the
            // population group after the transparent one is now a one-array-literal change a cheap,
            // GPU-device-free test (`tests::submission_order_draws_the_population_between_the_
            // opaque_and_transparent_buckets`) catches directly, instead of only being visible in a
            // live pixel capture nothing in the test suite ever ran.
            let (opaque, transparent) = self.draw_order(prepared, camera, floors);
            for group in SUBMISSION_ORDER {
                match group {
                    SubmissionGroup::Opaque => {
                        for &index in &opaque {
                            self.draw_one(&mut pass, prepared, index)?;
                        }
                    }
                    SubmissionGroup::Population => {
                        if let Some(characters) = self.character_pass.as_ref() {
                            // ⭐ M8 (A) ≙ `sub_445B70`: the body the camera is inside is not
                            // drawn. The original reads the camera for exactly this too — that
                            // function's whole body is `camera mode == 2 && mesh == dword_70E844`.
                            // ⭐ п.32: тем же списком кадр не рисует НЕЗАМЕЧЕННЫХ врагов —
                            // множество одно на проход тел и теней (`Self::set_unseen_characters`).
                            characters.draw_with_hidden(
                                &mut pass,
                                &self.camera_bind_group,
                                self.hidden_character,
                                &self.unseen_characters,
                            );
                        }
                        // Shadows right after the bodies that cast them and before the transparent
                        // bucket (`level/shadow_pass.rs`'s own "Order in the frame" note): a blended
                        // ground decal reads the depth buffer everything opaque so far has written
                        // (`depth_write: false`, so a shadow never itself occludes anything), and
                        // drawing it here -- rather than after transparent, or intermixed with
                        // halos/particles -- keeps it grouped with the solid geometry it visually
                        // belongs to instead of the level's decorative effect layers.
                        if let Some(shadows) = self.shadow_pass.as_ref() {
                            shadows.draw(&mut pass, &self.camera_bind_group);
                        }
                        // M5.3: the tactical hex overlay is grouped here, not after the transparent
                        // bucket -- the original's own `sub_585D60` draw call is a wholly separate
                        // legacy render pass with no documented interleaving against the 3D world's
                        // transparent geometry, so this port's own choice is to treat it as another
                        // blended ground decal alongside shadows (same depth-tested-not-written
                        // contract, drawn on top of the floor a body's shadow sits on, but still
                        // under a window pane or other transparent surface it would otherwise bleed
                        // through).
                        if let Some(grid) = self.grid_pass.as_ref() {
                            grid.draw(&mut pass, &self.camera_bind_group);
                        }
                    }
                    SubmissionGroup::Transparent => {
                        for &index in &transparent {
                            self.draw_one(&mut pass, prepared, index)?;
                        }
                    }
                }
            }
            // Halos last: they are additive, depth-tested but not depth-writing, so they must see
            // the finished depth buffer of everything solid in front of them. Their own vertex
            // data was rebuilt above, before the pass began.
            if let Some(halos) = self.halo_pass.as_ref() {
                halos.draw(&mut pass, &self.camera_bind_group);
            }
            // Particles after the solid geometry, for the same reason and with the same depth
            // rules: they are blended, depth-tested and never depth-writing, so what is in front of
            // them has to be in the depth buffer already. Their own vertices were rebuilt above.
            if let Some(particles) = self.particle_pass.as_ref() {
                particles.draw(&mut pass, &self.camera_bind_group);
            }
            // Блок D: событийные эффекты — последними из мира. Они блендятся и глубину не пишут,
            // как и всё остальное спрайтовое; вспышка взрыва обязана лечь ПОВЕРХ дыма уровня, а
            // не под ним.
            if let Some(events) = self.event_particle_pass.as_ref() {
                events.draw(&mut pass, &self.camera_bind_group);
            }
        }
        {
            // M8 block 9 ⭐ `HiddenMovementScreen`'s slot 15 (`sub_474CC0`) opens with
            // `device->Clear(0, 0, D3DCLEAR_TARGET, 0x00000000, 1.0f, 0)` -- colour ZERO, over the
            // world the engine has just finished drawing. That is what `pending_curtain` is: the
            // present blit still runs its clear, but with black instead of [`CLEAR_COLOR`] and
            // WITHOUT the blit itself, so nothing of the level survives to the overlay pass below.
            // Reproducing it here rather than as a black quad in the overlay is what makes the
            // whole frame black at any window size -- the shipped backdrop is 640x480 and every
            // pixel outside it is the `Clear`'s.
            let curtain = self.pending_curtain;
            let mut pass = frame
                .encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("level present blit"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: frame.color,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(if curtain {
                                CURTAIN_COLOR
                            } else {
                                CLEAR_COLOR
                            }),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    occlusion_query_set: None,
                    timestamp_writes: None,
                });
            if !curtain {
                pass.set_pipeline(&self.blit_pipeline);
                pass.set_bind_group(0, &self.blit_bind_group, &[]);
                pass.draw(0..3, 0..1);
            }
        }
        // M8.4: the interface last, over the finished frame. A separate pass with `LoadOp::Load`
        // rather than another draw inside the blit pass above: the blit CLEARS its attachment, so
        // anything drawn before it would be wiped, and the overlay needs alpha blending against
        // whatever the blit just wrote.
        {
            let ui = self
                .ui_pass
                .get_or_insert_with(|| super::ui_pass::UiPass::create(frame.device, frame.format));
            ui.set_frame(
                frame.device,
                frame.queue,
                &self.pending_ui,
                frame.width,
                frame.height,
                // ⭐ HiDPI: the quad destinations are logical layout pixels and this pass is the
                // seam that multiplies them back to the physical framebuffer — see
                // `UiPass::set_frame`'s doc.
                frame.ui_scale(),
            );
        }
        if let Some(ui) = self.ui_pass.as_ref() {
            if ui.quads_drawn() > 0 {
                let mut pass = frame
                    .encoder
                    .begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("level interface overlay"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: frame.color,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Load,
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        depth_stencil_attachment: None,
                        occlusion_query_set: None,
                        timestamp_writes: None,
                    });
                ui.draw(&mut pass);
            }
        }
        Ok(())
    }

    /// M8.4: what [`Self::render`] should draw over the finished frame on its NEXT call. Replaces
    /// the previous frame wholesale, the way [`Self::set_grid_overlay`] does -- the caller owns the
    /// whole overlay, not a diff of it.
    ///
    /// Takes no `device`/`queue`: the pictures and glyph atlases it names are uploaded inside
    /// [`Self::render`], where the real GPU handles are already in scope, and cached by key from
    /// then on. Same "caller sets, `render` uploads" contract every other mutable pass in this
    /// renderer follows.
    pub fn set_ui(&mut self, frame: super::ui::UiFrame) {
        self.pending_ui = frame;
    }

    /// M8 block 9 ≙ the `Clear` that opens `HiddenMovementScreen`'s render slot (`sub_474CC0`,
    /// `0x474CC0`): with the curtain up the finished world is thrown away and the frame is black
    /// before the interface overlay is drawn over it.
    ///
    /// Same "caller sets, [`Self::render`] applies" contract as [`Self::set_ui`], and pushed from
    /// the same place — see `GameScene::render`.
    pub fn set_curtain(&mut self, curtain: bool) {
        self.pending_curtain = curtain;
    }

    /// Whether the last [`Self::set_curtain`] asked for a blacked-out frame. Diagnostic, for a test
    /// that wants to name the state without reading pixels.
    #[must_use]
    pub fn curtain(&self) -> bool {
        self.pending_curtain
    }

    /// How many glyph quads the last [`Self::render`] drew. Diagnostic for a test that wants to
    /// know text really reached the GPU rather than being dropped by a missing font.
    #[must_use]
    pub fn text_glyphs_drawn(&self) -> usize {
        self.ui_pass
            .as_ref()
            .map_or(0, super::ui_pass::UiPass::glyphs_drawn)
    }

    /// How many PICTURE quads it drew -- the widget half of the same counter.
    #[must_use]
    pub fn ui_pictures_drawn(&self) -> usize {
        self.ui_pass
            .as_ref()
            .map_or(0, super::ui_pass::UiPass::pictures_drawn)
    }

    /// Both together.
    #[must_use]
    pub fn ui_quads_drawn(&self) -> usize {
        self.ui_pass
            .as_ref()
            .map_or(0, super::ui_pass::UiPass::quads_drawn)
    }

    /// How many distinct interface textures the overlay's cache holds.
    #[must_use]
    pub fn ui_textures_cached(&self) -> usize {
        self.ui_pass
            .as_ref()
            .map_or(0, super::ui_pass::UiPass::textures_cached)
    }

    /// M5.3: records `layers` as the tactical hex overlay content [`Self::render`] should upload
    /// and draw on its NEXT call -- it does not touch the GPU itself (no `device`/`queue`
    /// parameter at all), matching the "caller sets, `render` uploads" contract every other mutable
    /// pass in this renderer already follows (`SkinPass::update`/`ShadowPass::update`, both called
    /// from inside `render` where `frame.device`/`frame.queue` are already in scope). A caller that
    /// calls this several times before the next `render` only pays for the LAST one: each call
    /// simply overwrites [`Self::pending_grid_overlay`].
    ///
    /// Deliberately NOT part of [`Self::render`]'s own signature: which hexes are highlighted is
    /// live gameplay/UI state (`crate::level::scene::GameScene`'s squad/grid/toggle), not anything
    /// [`PreparedLevel`] -- an immutable, possibly-shared level snapshot -- could carry, and adding
    /// a parameter to `render` would have forced every existing caller (the corpus capture tests,
    /// `examples/shoot.rs`) to thread one through even though none of them care about this overlay.
    pub fn set_grid_overlay(&mut self, layers: GridOverlayLayers) {
        self.pending_grid_overlay = Some(layers);
    }

    /// ⭐ KDR-147/TD-H03: записывает штрихи белых контуров зон видимости (`sub_443FA0`,
    /// материал `purewhite`), которые следующий [`Self::render`] зальёт в пятый слот пасса
    /// тактических меток — см. [`Self::set_grid_overlay`]'s «caller sets, `render` uploads»
    /// контракт. Пустой список (конусы выключены) — легальная константа: слот просто
    /// перестаёт рисоваться, [`GridPass::update_contours`]'s content-equality skip делает
    /// повторную заливку того же «пусто» бесплатной.
    pub fn set_visibility_contours(&mut self, strokes: Vec<ContourStroke>) {
        self.pending_visibility_contours = Some(strokes);
    }

    /// M5.5b: queues a body's OWN world position/facing to override whatever
    /// [`PreparedLevel::characters`]'s load-time `position`/`facing_degrees` it was drawn with --
    /// [`Self::render`]'s NEXT call applies it (via `SkinPass::set_transform`) before that pass's
    /// own `update`, same "caller sets, `render` applies" contract as [`Self::set_grid_overlay`].
    ///
    /// ⛔ `index` индексирует [`PreparedLevel::characters`] — и это **НЕ** индекс
    /// `crate::level::scene::PopulationPlacement`, что бы ни утверждал этот же комментарий до
    /// 2026-08-16. Тела, которые не рисуются (торговцы, несобравшиеся скины), в `characters` не
    /// попадают вовсе, и с первого же пропуска нумерации расходятся: на `china_town` их `71`
    /// против `68`. Переводчик один — `crate::level::scene::GameScene::drawn_body`; звать этот
    /// метод, минуя его, значит двигать чужую модель или не двигать ничего.
    ///
    /// **This alone does NOT change which clip the body is playing** -- only the rigid position/
    /// rotation ([`SkinPass::set_transform`]'s own doc). M5.5b shipped this method with no sibling
    /// at all (a walking body's legs never animated a walk cycle, `oracle/KNOWN_DIVERGENCES.md`'s
    /// M5.5b entry); M5.5c added [`Self::set_character_action_override`] as the paired call a real
    /// walker (`crate::level::scene::GameScene`) now ALSO makes every frame it pushes this one, so
    /// the two together move a walking body AND animate it -- but this method by itself still only
    /// ever touches placement, exactly as before.
    pub fn set_character_transform_override(
        &mut self,
        index: usize,
        position: [f32; 3],
        facing_degrees: f32,
    ) {
        self.pending_character_overrides
            .push((index, Vec3::from_array(position), facing_degrees));
    }

    /// ⭐ KDR-97: ставит в очередь матрицу модели для дроу `draw_index` — визуальная
    /// половина анимации детали уровня (створка двери). Матрица — в представлении
    /// `PreparedDraw::model` (engine `Matrix3`, прогнанный через
    /// [`super::camera::engine_matrix3_to_glam`]). [`Self::render`]'s NEXT call applies it
    /// to EVERY stage of that draw, same "caller sets, `render` applies" contract as
    /// [`Self::set_character_transform_override`]; the override survives until another call
    /// for the same index — the scene pushes animated parts EVERY frame, so a level rebuild
    /// (which drops this [`GpuLevel`]) re-arms itself on the next frame.
    ///
    /// `draw_index` индексирует `prepared.draws` ровно так, как их пронумеровала сборка
    /// уровня (legacy-пакеты, затем multipass, затем смежные `merge`-приложения); переводчик
    /// один — `crate::level::scene`'s статическая сборка, зовущий минуя её значит двигать
    /// чужой кусок геометрии.
    pub fn set_draw_model_override(&mut self, draw_index: usize, model: [f32; 16]) {
        self.pending_draw_model_overrides.push((draw_index, model));
    }

    /// ⭐ KDR-100: модели лежащих предметов ЭТОГО кадра — тот же контракт «вызывающий кладёт,
    /// [`Self::render`] заливает», что у дверей и подсветки. Сцена зовёт КАЖДЫЙ кадр (содержимое
    /// `[GameScene::world_drops]` — живое состояние), поэтому пересборка уровня ничего не теряет.
    ///
    /// `kinds` — виды, на которые ссылаются `items` (по [`ScatteredItemDraw::kind`]); повторная
    /// посылка уже известного вида (`Arc::ptr_eq`) бесплатна, GPU-ресурсы строит только
    /// [`SkinPass`], при первом появлении вида в кадре — как у оригинала: скин предмета грузится
    /// при создании `ScatteredItem` (`[ДИЗ 0x40F350]`).
    pub fn set_scattered_items(
        &mut self,
        kinds: Vec<Arc<ScatteredItemKind>>,
        items: Vec<ScatteredItemDraw>,
    ) {
        self.pending_scattered_items = Some((kinds, items));
    }

    /// ⭐ KDR-100 диагностический шов: сколько моделей лежащих предметов и сколько их видов
    /// вошло в ПОСЛЕДНИЙ нарисованный кадр. `None` — кадр ещё не рисовался.
    #[must_use]
    pub fn scattered_item_stats(&self) -> Option<(usize, usize)> {
        self.character_pass
            .as_ref()
            .map(|characters| characters.scattered_item_stats())
    }

    /// ⭐ KDR-97 диагностический шов: какая матрица сейчас ОВЕРРАЙЖЕНА у дроу
    /// `draw_index` — то, что Applied в прошлом `render`'е, а не поставлено в очередь.
    #[must_use]
    pub fn draw_model_override(&self, draw_index: usize) -> Option<&[f32; 16]> {
        self.draw_model_overrides.get(&draw_index)
    }

    /// M5.5c: queues a request for body `index` to switch to `action` right now
    /// (`SkinPass::set_character_action`'s own doc -- `sub_448B40`'s externally-triggered switch).
    /// [`Self::render`]'s NEXT call applies it, same "caller sets, `render` applies" contract as
    /// [`Self::set_character_transform_override`] -- and, like that method, does not itself touch
    /// the GPU. `index` is the same index [`Self::set_character_transform_override`] uses.
    pub fn set_character_action_override(&mut self, index: usize, action: Action) {
        self.pending_character_action_overrides
            .push((index, action));
    }

    /// ⭐ KDR-41: заказ смены действия С ВЫБРАННЫМ вариантом клипа — `+0x160` оригинала
    /// (`[ДИЗ 0x44A107..0x44A10E]`), который порт держит на стороне логики. Живой писатель один —
    /// смерть (`crate::level::scene::GameScene::lay_corpse`): вариант клипа смерти выбирается
    /// один раз и обязан доезжать до рендера и в этот кадр, и при каждой пересборке. `None` в
    /// `clip` — играть нечего/вариант не выбран (пустая death-ячейка): заказ остаётся, инстанс
    /// сам отфолбэкает. Применение в [`Self::render`] — вместе с
    /// [`Self::set_character_action_override`], ПОСЛЕ восстановлений.
    pub fn set_character_action_clip_override(
        &mut self,
        index: usize,
        action: Action,
        clip: Option<usize>,
    ) {
        self.pending_character_action_clip_overrides
            .push((index, action, clip));
    }

    /// ⭐ `R4d`: ставит в очередь ВОССТАНОВЛЕНИЕ движения тела `index` — «оно уже играет `action`,
    /// начатое на `since_clock`». Отличия от [`Self::set_character_action_override`] и почему их
    /// три — `SkinPass::restore_character_action`; кто зовёт —
    /// `crate::level::scene::GameScene::all_body_actions`, из ветки СБОРКИ уровня.
    ///
    /// ⭐ KDR-41: `fixed_clip` — вариант клипа с той же стороны логики, что и строка; у живых тел
    /// `None` (вариант перебирает инстанс), у трупа — номер клипа смерти из дома показа.
    pub fn restore_character_action_override(
        &mut self,
        index: usize,
        action: Action,
        since_clock: f32,
        fixed_clip: Option<usize>,
    ) {
        self.pending_character_action_restores
            .push((index, action, since_clock, fixed_clip));
    }

    /// Какую строку матрицы клипов тело `index` играет прямо сейчас и с какого показания часов —
    /// диагностический шов `R4d`, пара к [`Self::character_stance_pools`] и с той же оговоркой про
    /// «видно применённое, а не поставленное в очередь».
    #[must_use]
    pub fn character_action(&self, index: usize) -> Option<(Action, f32)> {
        self.character_pass.as_ref()?.character_action(index)
    }

    /// ⭐ KDR-41 диагностический шов: какую пару (строка, клип внутри строки) тело `index` играет
    /// прямо сейчас — тот самый `+0x160` оригинала, снятый с рендера ПОСЛЕ применения пушей.
    #[must_use]
    pub fn character_clip(&self, index: usize) -> Option<(Action, usize)> {
        self.character_pass.as_ref()?.character_clip(index)
    }

    /// M5.9: queues a request for body `index` to switch to a different stance block's clip pools
    /// right now (`SkinPass::set_character_stance_pools`'s own doc — `sub_449800`, the whole
    /// animation side of the original's stance change). [`Self::render`]'s NEXT call applies it,
    /// same "caller sets, `render` applies" contract as
    /// [`Self::set_character_action_override`]; `index` is the same index that method uses.
    pub fn set_character_stance_pools_override(&mut self, index: usize, pools: StancePools) {
        self.pending_character_stance_pools.push((index, pools));
    }

    /// ⭐ 2026-08-14 (round 3): queues the PROP body `index` holds in its right hand
    /// (`SkinPass::set_held_kind`'s own doc — `GraphHuman` slot 9 feeding the model of the ACTIVE
    /// item, not of slot `3`). [`Self::render`]'s NEXT call applies it, same "caller sets, `render`
    /// applies" contract as [`Self::set_character_stance_pools_override`]; `index` is the same index
    /// that method uses, and `kind` indexes [`PreparedLevel::character_kinds`] exactly as
    /// [`PlacedCharacterInstance::held_kind`] does.
    ///
    /// `None` empties the hand. Unlike the transform override this is a "switch now" request, not a
    /// per-frame pin: the prop stays until something swaps it again.
    pub fn set_character_held_kind_override(&mut self, index: usize, kind: Option<usize>) {
        self.pending_character_held_kinds.push((index, kind));
    }

    /// ⭐ Тело, которое рендер не рисует, потому что из его глаз смотрят
    /// ([`Self::hidden_character`], `sub_445B70`). Индекс — РИСУЕМОГО тела; переводит
    /// `crate::level::scene::GameScene::drawn_body`, и делать это обязан вызывающий.
    pub fn set_hidden_character(&mut self, drawn: Option<usize>) {
        self.hidden_character = drawn;
    }

    /// Что сейчас скрыто ([`Self::set_hidden_character`]) — диагностический шов.
    #[must_use]
    pub fn hidden_character(&self) -> Option<usize> {
        self.hidden_character
    }

    /// ⭐ п.32 аудита (туман войны): РИСУЕМЫЕ тела, которых кадр НЕ рисует — враги, ещё не
    /// замеченные стороной игрока на этой карте. Ставится КАЖДЫЙ кадр (состав — живое состояние
    /// видимости), применяется в [`Self::render`]: проход тел
    /// ([`SkinPass::draw_with_hidden`]) и тени ([`ShadowPass::set_unseen`]) читают одно и то же
    /// множество. «Чёрных клеток» тумана НЕТ — гейт только сущностей, как у оригинала.
    pub fn set_unseen_characters(&mut self, drawn: &[usize]) {
        self.unseen_characters = drawn.iter().copied().collect();
    }

    /// Что сейчас в тумане ([`Self::set_unseen_characters`]) — диагностический шов: приёмка
    /// тумана мерит множество, не пиксели.
    #[must_use]
    pub fn unseen_characters(&self) -> &std::collections::HashSet<usize> {
        &self.unseen_characters
    }

    /// Which kind body `index` is holding as a prop right now — `None` for an empty hand, and for
    /// a level with no character pass at all. Diagnostic/test seam, the role
    /// [`Self::grid_stats`] plays for the overlay; ⚠️ reads the state the LAST [`Self::render`]
    /// applied, so a queued-but-unapplied override is not visible here.
    #[must_use]
    pub fn character_held_kind(&self, index: usize) -> Option<usize> {
        self.character_pass.as_ref()?.held_kind(index)
    }

    /// Какую строку матрицы клипов тело `index` играет прямо сейчас — тот же диагностический шов,
    /// что [`Self::character_held_kind`], и с той же оговоркой: видно состояние, применённое
    /// ПОСЛЕДНИМ [`Self::render`], а не поставленное в очередь
    /// [`Self::set_character_stance_pools_override`].
    #[must_use]
    pub fn character_stance_pools(&self, index: usize) -> Option<StancePools> {
        self.character_pass.as_ref()?.character_stance_pools(index)
    }

    /// Hexes currently drawn per tactical overlay slot (`[path, front, joint, land]`,
    /// [`super::grid_pass::GridOverlayLayers::slots`]'s own order) -- `[0, 0, 0, 0]` when the level
    /// resolved no grid overlay material at all. Diagnostic and device-test seam, the role
    /// [`Self::shadow_stats`]-equivalent accessors play for every other pass in this renderer.
    #[must_use]
    pub fn grid_stats(&self) -> [usize; 4] {
        self.grid_pass.as_ref().map_or([0; 4], GridPass::stats)
    }

    /// ⭐ KDR-147/TD-H03: отрезки белого контура (`purewhite`), залитые последним
    /// [`Self::render`], — диагностический шов пятого слота, как [`Self::grid_stats`].
    #[must_use]
    pub fn contour_stats(&self) -> usize {
        self.grid_pass
            .as_ref()
            .map_or(0, GridPass::contour_segments)
    }

    #[must_use]
    pub const fn stats(&self) -> GpuStats {
        self.stats
    }

    /// Opaque draw indices in their existing material-grouped order, and separately the
    /// transparent bucket's indices sorted farthest-from-camera first (Task B6), after filtering
    /// both buckets by `floors` (M2.4). Returned as two separate lists (rather than one
    /// concatenated list, pre-M4.6) so `render` can submit the population's own draw calls between
    /// them (`oracle/KNOWN_DIVERGENCES.md`'s M4.6 entry). `prepared.draws` is guaranteed
    /// index-parallel to `self.draws` by the `Arc::ptr_eq` identity check earlier in `render`.
    fn draw_order(
        &self,
        prepared: &PreparedLevel,
        camera: &Camera,
        floors: FloorVisibility,
    ) -> (Vec<usize>, Vec<usize>) {
        let mut opaque = Vec::with_capacity(self.draws.len());
        let mut transparent: Vec<(usize, f32)> = Vec::new();
        let camera_position = camera.position();
        for (index, draw) in self.draws.iter().enumerate() {
            if !self.floor_visible(draw.floor, floors) {
                continue;
            }
            if draw.transparent {
                let model = Mat4::from_cols_array(&prepared.draws[index].model);
                let centroid = Vec3::from_array(prepared.draws[index].centroid);
                let world_centroid = model.transform_point3(centroid);
                transparent.push((index, world_centroid.distance_squared(camera_position)));
            } else {
                opaque.push(index);
            }
        }
        // Farthest first: every distance is a squared Euclidean norm of finite, validated
        // coordinates, so it is never NaN and `total_cmp` is exact and total here.
        transparent.sort_by(|(_, a), (_, b)| b.total_cmp(a));
        (
            opaque,
            transparent.into_iter().map(|(index, _)| index).collect(),
        )
    }

    /// Submits every stage of one draw (by index into both `self.draws` and `prepared.draws`),
    /// shared by `render`'s opaque and transparent submission loops (M4.6 factored this out so the
    /// population could be drawn between them without duplicating the per-stage pipeline/texture
    /// binding logic).
    fn draw_one(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        prepared: &PreparedLevel,
        index: usize,
    ) -> Result<(), GpuError> {
        let draw = &self.draws[index];
        pass.set_vertex_buffer(0, draw.vertex.slice(..));
        // Волна 3 (сток ВЗ): индексы u32 — basis pd_5floor несёт 74272 вершины.
        pass.set_index_buffer(draw.index.slice(..), wgpu::IndexFormat::Uint32);
        // Design doc §2: one draw call per stage, in order, over the same buffers.
        for (stage_index, stage) in draw.stages.iter().enumerate() {
            // `KDR_DEBUG_LIGHTMAP_ONLY`: keep only the base stage (whose texture the
            // shaders replace with flat grey) and the `$lightmap` stages that multiply
            // against it. An additive or reflection stage on top would wash out exactly
            // the localized detail this diagnostic exists to look for.
            if self.debug_lightmap != LightmapDebug::Off
                && stage_index > 0
                && stage.pipeline_key.shader != ShaderKind::StageLightmap
            {
                continue;
            }
            // Invariant: a pipeline was built for every stage's key at create time (`keys`
            // in `create` is exactly `self.draws.iter().flat_map(|draw| draw.stages...)`).
            // Holds today; returned as a `GpuError` rather than a panic/`expect` because
            // this crate stays panic-free on data paths.
            let Some(pipeline) = self.pipelines.get(&stage.pipeline_key) else {
                return Err(GpuError::MissingPipeline {
                    draw: prepared.draws[index].name.clone(),
                });
            };
            pass.set_pipeline(pipeline);
            let texture = &self.textures[stage.texture];
            let texture_bind_group = if stage.clamp {
                &texture.clamp_bind_group
            } else {
                &texture.wrap_bind_group
            };
            pass.set_bind_group(1, texture_bind_group, &[]);
            pass.set_bind_group(2, &stage.bind_group, &[]);
            pass.draw_indexed(0..draw.indices, 0, 0..1);
        }
        Ok(())
    }

    /// [`Floor::Unassigned`] always renders. [`FloorVisibility::GroundOnly`] keeps only the
    /// level's lowest [`Floor::Numbered`] value (`self.ground_floor`) -- the original's "roof off"
    /// state -- and hides every other numbered floor. A level with no numbered floor at all (the
    /// `transient/floors` fallback path) has `ground_floor == None`, so `GroundOnly` degrades to
    /// showing nothing numbered rather than picking an arbitrary one.
    fn floor_visible(&self, floor: Floor, floors: FloorVisibility) -> bool {
        match (floors, floor) {
            (FloorVisibility::All, _) | (_, Floor::Unassigned | Floor::Sky) => true,
            (FloorVisibility::GroundOnly, Floor::Numbered(number)) => {
                Some(number) == self.ground_floor
            }
        }
    }
}

/// M2.7 item 3 (batching/culling), measurement side. What one call to [`GpuLevel::render`] would
/// actually submit for a given camera pose and [`FloorVisibility`]: how many `draw_indexed` calls
/// go out, and how many times consecutive calls in `render`'s own submission order (opaque bucket
/// in material-grouped order, then the transparent bucket back-to-front) rebind a different
/// [`PipelineKey`] or a different base-texture bind group. This mirrors `draw_order`'s
/// bucketing/sort and `create_draw`/`pipeline_key_for_stage`'s per-stage key/texture resolution
/// exactly, but needs only a [`PreparedLevel`] -- no `wgpu::Device`, no [`GpuLevel`] -- so it can
/// run in a CPU-only test across the real 32-map corpus instead of only the handful of maps the
/// GPU-backed capture tests cover. See the M2.7 report for what this measured and why (or why not)
/// anything was built on top of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FrameSubmissionStats {
    /// [`PreparedDraw`]s that pass the `floors` filter (opaque + transparent buckets combined).
    pub visible_draws: usize,
    /// Individual `draw_indexed` calls: one per stage of each visible draw.
    pub draw_calls: usize,
    /// How many of the `draw_calls.saturating_sub(1)` consecutive pairs, in submission order, bind
    /// a different [`PipelineKey`] than the one before it.
    pub pipeline_switches: usize,
    /// How many of the same consecutive pairs bind a different base-texture bind group (texture
    /// index + wrap/clamp choice).
    pub texture_switches: usize,
}

#[must_use]
pub fn frame_submission_stats(
    prepared: &PreparedLevel,
    camera: &Camera,
    floors: FloorVisibility,
) -> FrameSubmissionStats {
    let ground_floor = prepared
        .draws
        .iter()
        .filter_map(|draw| match draw.floor {
            Floor::Numbered(number) => Some(number),
            Floor::Unassigned | Floor::Sky => None,
        })
        .min();
    let floor_visible = |floor: Floor| match (floors, floor) {
        (FloorVisibility::All, _) | (_, Floor::Unassigned | Floor::Sky) => true,
        (FloorVisibility::GroundOnly, Floor::Numbered(number)) => Some(number) == ground_floor,
    };
    let lightmapped = prepared.lightmap.is_some();
    let camera_position = camera.position();
    let mut opaque = Vec::with_capacity(prepared.draws.len());
    let mut transparent: Vec<(usize, f32)> = Vec::new();
    for (index, draw) in prepared.draws.iter().enumerate() {
        if !floor_visible(draw.floor) {
            continue;
        }
        if draw_is_transparent(&draw.state, &draw.stages) {
            let model = Mat4::from_cols_array(&draw.model);
            let centroid = Vec3::from_array(draw.centroid);
            let world_centroid = model.transform_point3(centroid);
            transparent.push((index, world_centroid.distance_squared(camera_position)));
        } else {
            opaque.push(index);
        }
    }
    transparent.sort_by(|(_, a), (_, b)| b.total_cmp(a));
    let order = opaque
        .into_iter()
        .chain(transparent.into_iter().map(|(index, _)| index));

    let mut stats = FrameSubmissionStats::default();
    let mut previous: Option<(PipelineKey, usize, bool)> = None;
    for index in order {
        let draw = &prepared.draws[index];
        stats.visible_draws += 1;
        let cull = effective_cull(draw.state.cull, draw.floor, draw.polarity);
        let front_face = effective_front_face(draw.floor, draw.polarity);
        for stage in &draw.stages {
            let key = pipeline_key_for_stage(
                stage,
                draw.folds_lightmap,
                lightmapped,
                cull,
                front_face,
                draw.floor,
            );
            let (texture_index, clamp) = match stage.source {
                StageSource::Texture(texture_index) => (texture_index, stage.clamp),
                StageSource::Lightmap => (draw.texture, false),
            };
            if let Some((previous_key, previous_texture, previous_clamp)) = previous {
                if previous_key != key {
                    stats.pipeline_switches += 1;
                }
                if previous_texture != texture_index || previous_clamp != clamp {
                    stats.texture_switches += 1;
                }
            }
            previous = Some((key, texture_index, clamp));
            stats.draw_calls += 1;
        }
    }
    stats
}

struct Layouts {
    camera: wgpu::BindGroupLayout,
    texture: wgpu::BindGroupLayout,
    draw: wgpu::BindGroupLayout,
}
impl Layouts {
    /// `lightmapped` adds the atlas texture + sampler to the per-base-texture group, so the
    /// multiply shader reaches both maps without a fourth bind group.
    fn new(device: &wgpu::Device, lightmapped: bool) -> Self {
        let camera = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("level camera layout"),
            // Fragment-visible too: the `KDR_DEBUG_LIGHTMAP_ONLY` diagnostic
            // ([`LightmapDebug`]) rides in this uniform and is read in the fragment stage.
            entries: &[uniform_entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT)],
        });
        let mut texture_entries = vec![texture_entry(0), sampler_entry(1)];
        if lightmapped {
            texture_entries.push(texture_entry(2));
            texture_entries.push(sampler_entry(3));
        }
        let texture = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("level texture layout"),
            entries: &texture_entries,
        });
        // M2.2: the fragment shader now also reads `draw.alpha_ref`/`draw.lightmap_enable`.
        let draw = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("level draw layout"),
            entries: &[uniform_entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT)],
        });
        Self {
            camera,
            texture,
            draw,
        }
    }
}
fn texture_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}
fn sampler_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    }
}
fn uniform_entry(binding: u32, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

/// The atlas view + sampler appended to every base-texture bind group when lightmaps are active.
struct LightmapBinding<'a> {
    view: &'a wgpu::TextureView,
    sampler: &'a wgpu::Sampler,
}

/// One additional mip level ready to upload: dimensions plus tightly-packed RGBA8 bytes,
/// regardless of whether it came from a shipped DDS chain or this port's own generated one (M2.7
/// item 2 -- [`mip_upload_levels`] is what makes the two sources look identical from here on).
struct MipUploadLevel {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

/// Resolves level 0's mip chain (M2.7 item 2): `nomipmap` uploads a single level; otherwise
/// prefers `decoded`'s own shipped DDS mip levels over a generated chain where they exist ("prefer
/// the shipped mips over generated ones where they exist" -- that is what the original loaded);
/// only generates a chain by hand when there is nothing shipped to use instead. Returns the levels
/// AFTER level 0 -- `decoded.rgba`/`width`/`height` remain level 0 itself, uploaded separately by
/// the caller.
fn mip_upload_levels(decoded: &DecodedTexture, no_mipmap: bool) -> Vec<MipUploadLevel> {
    if no_mipmap {
        return Vec::new();
    }
    if !decoded.shipped_mips.is_empty() {
        return decoded
            .shipped_mips
            .iter()
            .map(|mip| MipUploadLevel {
                width: mip.width,
                height: mip.height,
                rgba: mip.rgba.clone(),
            })
            .collect();
    }
    super::mipmap::generate_mip_chain(decoded.width, decoded.height, &decoded.rgba)
        .into_iter()
        .enumerate()
        // The generated chain halves by rounding UP, because that is what the original's own
        // generator does (`sub_4F5870` @ `0x4F5870`); wgpu, like every modern API, defines mip
        // level N of a texture as `max(1, base >> N)` -- rounding DOWN -- and rejects a
        // `write_texture` whose extent does not match. The two agree for every power-of-two
        // texture (which is all the original's D3D7 hardware could sample anyway), and diverge
        // from the first odd dimension onward for anything else. Rather than resample the
        // original's levels into wgpu's sizes (which would upload data the original never
        // produced), stop the chain at that first divergence: the base level is always uploaded,
        // and a non-power-of-two texture simply gets a shorter chain here.
        .take_while(|(index, mip)| {
            let shift = u32::try_from(*index + 1).unwrap_or(u32::BITS);
            let expected = |size: u32| size.checked_shr(shift).unwrap_or(0).max(1);
            mip.width == expected(decoded.width) && mip.height == expected(decoded.height)
        })
        .map(|(_, mip)| MipUploadLevel {
            width: mip.width,
            height: mip.height,
            rgba: mip.rgba,
        })
        .collect()
}

/// Bounds a texture's total mip level count (1 base level + `extra_levels`) to what wgpu will
/// actually accept for a `width`x`height` base level: `floor(log2(max(width, height))) + 1`, the
/// point at which repeated halving reaches 1x1 and there is nothing smaller left to mip into
/// (matches `wgpu::TextureDescriptor::mip_level_count`'s own validation).
///
/// Review finding: nothing bounded `1 + extra_levels.len()` against this before -- a malformed or
/// hostile shipped DDS `dwMipMapCount` (e.g. `15` declared over a 512x512 base, whose valid chain
/// is only 10 levels; `dds.rs` clamps the declared count to `[1, 32]`, not to what these
/// dimensions actually support) could request more levels than wgpu allows. wgpu then returns
/// `CreateTextureError::InvalidMipLevelCount` to its uncaptured-error handler, and since the
/// production render path (`GameScene::render` -> `GpuLevel::create`) never pushes an error scope
/// around texture creation, that **panics the process** on untrusted shipped data -- which this
/// crate is documented not to do. Returns the bounded count and, when it had to truncate, a
/// diagnostic describing what was requested vs used (this crate's "diagnostics rather than silent
/// fallbacks/panics" convention).
fn bounded_mip_level_count(
    width: u32,
    height: u32,
    extra_levels: usize,
) -> Result<(u32, Option<String>), GpuError> {
    let requested = 1u32
        .checked_add(
            u32::try_from(extra_levels).map_err(|_| GpuError::ArithmeticOverflow {
                resource: "mip level count",
            })?,
        )
        .ok_or(GpuError::ArithmeticOverflow {
            resource: "mip level count",
        })?;
    // `max_dim.max(1)` keeps this well-defined for the (already-rejected-elsewhere) zero-dimension
    // case rather than computing `leading_zeros()` of `0`, which would otherwise claim 32 valid
    // levels for a texture that has none.
    let max_dim = width.max(height).max(1);
    let max_allowed = u32::BITS - max_dim.leading_zeros();
    if requested > max_allowed {
        Ok((
            max_allowed,
            Some(format!(
                "{width}x{height} texture requests {requested} mip levels but only \
                 {max_allowed} are valid for these dimensions; truncating"
            )),
        ))
    } else {
        Ok((requested, None))
    }
}

#[allow(clippy::too_many_arguments)]
fn create_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    key: &str,
    decoded: &DecodedTexture,
    no_mipmap: bool,
    sampler: &wgpu::Sampler,
    clamp_sampler: &wgpu::Sampler,
    layout: &wgpu::BindGroupLayout,
    limits: &wgpu::Limits,
    lightmap: Option<&LightmapBinding<'_>>,
) -> Result<GpuTexture, GpuError> {
    validate_texture_for_limits("GPU texture", decoded, limits)?;
    let mut extra_levels = mip_upload_levels(decoded, no_mipmap);
    let (mip_level_count, truncation_diagnostic) =
        bounded_mip_level_count(decoded.width, decoded.height, extra_levels.len())?;
    if let Some(message) = truncation_diagnostic {
        eprintln!("kdr gpu texture {key:?}: {message}");
    }
    // `mip_level_count` only ever DECREASES `1 + extra_levels.len()` above (never increases it),
    // so `mip_level_count - 1` never exceeds `extra_levels.len()`.
    extra_levels.truncate((mip_level_count - 1) as usize);
    let bytes_per_row = rgba8_bytes_per_row(decoded.width)?;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("level RGBA8 texture"),
        size: wgpu::Extent3d {
            width: decoded.width,
            height: decoded.height,
            depth_or_array_layers: 1,
        },
        mip_level_count,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        // Gamma-encoded 8-bit bytes, kept raw all the way to the (also non-sRGB) intermediate
        // render target -- the blending-space decision this milestone made: the original is a
        // fixed-function device blending 8-bit gamma-encoded framebuffer bytes directly. Every
        // additional mip level (M2.7 item 2) is uploaded the same way: raw gamma-encoded bytes,
        // never linearized -- `super::mipmap`'s own doc comment explains why generated levels are
        // averaged in gamma space, and a shipped DDS level is whatever the file already had.
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::ImageCopyTexture {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &decoded.rgba,
        wgpu::ImageDataLayout {
            offset: 0,
            bytes_per_row: Some(bytes_per_row),
            rows_per_image: Some(decoded.height),
        },
        wgpu::Extent3d {
            width: decoded.width,
            height: decoded.height,
            depth_or_array_layers: 1,
        },
    );
    for (index, level) in extra_levels.iter().enumerate() {
        // `index + 1` never approaches `u32::MAX` in practice (bounded by `mip_level_count`
        // above, itself bounded by `MAX_MIP_LEVELS`/a generated chain's `log2` depth), but this
        // keeps the crate's panic-free-on-data-paths posture instead of an unchecked cast.
        let mip_level = u32::try_from(index + 1).map_err(|_| GpuError::ArithmeticOverflow {
            resource: "mip level index",
        })?;
        let level_bytes_per_row = rgba8_bytes_per_row(level.width)?;
        queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &texture,
                mip_level,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &level.rgba,
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(level_bytes_per_row),
                rows_per_image: Some(level.height),
            },
            wgpu::Extent3d {
                width: level.width,
                height: level.height,
                depth_or_array_layers: 1,
            },
        );
    }
    // The default view descriptor covers every uploaded mip level (`base_mip_level: 0`,
    // `mip_level_count: None` = "all remaining"), so the trilinear samplers above can actually
    // sample across them.
    let view = texture.create_view(&Default::default());
    let build_bind_group = |label: &str, base_sampler: &wgpu::Sampler| {
        let mut entries = vec![
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(base_sampler),
            },
        ];
        if let Some(lightmap) = lightmap {
            entries.push(wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(lightmap.view),
            });
            entries.push(wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::Sampler(lightmap.sampler),
            });
        }
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout,
            entries: &entries,
        })
    };
    let wrap_bind_group = build_bind_group("level texture (wrap)", sampler);
    let clamp_bind_group = build_bind_group("level texture (clamp)", clamp_sampler);
    Ok(GpuTexture {
        _texture: texture,
        wrap_bind_group,
        clamp_bind_group,
    })
}
/// Upload a decoded texture with no bind group of its own; the atlas is referenced by every
/// base-texture bind group instead.
fn create_plain_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    decoded: &DecodedTexture,
    limits: &wgpu::Limits,
) -> Result<wgpu::Texture, GpuError> {
    validate_texture_for_limits("lightmap atlas", decoded, limits)?;
    let bytes_per_row = rgba8_bytes_per_row(decoded.width)?;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("level lightmap atlas"),
        size: wgpu::Extent3d {
            width: decoded.width,
            height: decoded.height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        // Same blending-space decision as the base texture above: raw gamma-encoded bytes.
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::ImageCopyTexture {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &decoded.rgba,
        wgpu::ImageDataLayout {
            offset: 0,
            bytes_per_row: Some(bytes_per_row),
            rows_per_image: Some(decoded.height),
        },
        wgpu::Extent3d {
            width: decoded.width,
            height: decoded.height,
            depth_or_array_layers: 1,
        },
    );
    Ok(texture)
}

fn create_draw(
    device: &wgpu::Device,
    draw: &PreparedDraw,
    layout: &wgpu::BindGroupLayout,
    limits: &wgpu::Limits,
    lightmapped: bool,
) -> Result<GpuDraw, GpuError> {
    validate_draw_for_limits(draw, limits)?;
    let vertex = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("level vertices"),
        contents: bytemuck::cast_slice(&draw.vertices),
        usage: wgpu::BufferUsages::VERTEX,
    });
    let index = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("level indices"),
        contents: bytemuck::cast_slice(&draw.indices),
        usage: wgpu::BufferUsages::INDEX,
    });
    let cull = effective_cull(draw.state.cull, draw.floor, draw.polarity);
    let front_face = effective_front_face(draw.floor, draw.polarity);
    let mut stages = Vec::with_capacity(draw.stages.len());
    for stage in &draw.stages {
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("level stage transform"),
            contents: bytemuck::bytes_of(&DrawUniform {
                model: draw.model,
                uv_scale: stage.uv_scale,
                // Design doc §3: no alphaFunc, or an unmodeled spelling, disables the discard.
                alpha_ref: stage.alpha_test.unwrap_or(-1.0),
                // Design doc §4: `nolightmap` feeds the neutral gamma-space value instead of
                // adding a second pipeline permutation -- only meaningful for the folded pipeline;
                // every other shader ignores this field. `draw.folds_lightmap` is true for exactly
                // the single [`PreparedStage`] a legacy draw carries.
                lightmap_enable: if !draw.folds_lightmap || draw.state.lightmapped {
                    1.0
                } else {
                    0.0
                },
                // M2.6: the create-time value for BOTH of these is always the non-animated
                // default -- `GpuLevel::render` recomputes and rewrites them every frame for a
                // [`Floor::Sky`] draw or a stage with [`PreparedStage::has_per_frame_animation`]
                // BEFORE the first real draw call of any given frame, so what is written here is
                // never actually sampled for those stages; it only stays live, as-is, for the
                // (overwhelmingly common) stages that are neither.
                tex_transform: IDENTITY_MAT4,
                color_multiplier: [1.0, 1.0, 1.0, 1.0],
            }),
            // `COPY_DST` (unused before M2.5's `Floor::Sky` fix) lets `GpuLevel::render` rewrite
            // this uniform every frame -- for a [`Floor::Sky`] draw's `model` field so its cube
            // stays centered on the current camera position, and (M2.6) for any stage's
            // `tex_transform`/`color_multiplier` if it carries dynamic `rgbGen`/`alphaGen`/`tcMod`
            // state. Every other draw's uniform is written once, here, and never again, so this
            // costs those draws nothing.
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("level stage transform"),
            layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        let texture = match stage.source {
            StageSource::Texture(index) => index,
            // Design doc §3: an ordinary `$lightmap` stage of a general multipass draw has no
            // named texture of its own -- its bind group only needs the atlas (bindings 2/3),
            // present in every texture's bind group for a lightmapped level, so any valid texture
            // index works. Reuse the draw's own primary texture rather than picking arbitrarily.
            StageSource::Lightmap => draw.texture,
        };
        stages.push(GpuStageDraw {
            texture,
            clamp: stage.clamp,
            pipeline_key: pipeline_key_for_stage(
                stage,
                draw.folds_lightmap,
                lightmapped,
                cull,
                front_face,
                draw.floor,
            ),
            uniform,
            bind_group,
        });
    }
    Ok(GpuDraw {
        vertex,
        index,
        indices: draw.indices.len() as u32,
        transparent: draw_is_transparent(&draw.state, &draw.stages),
        floor: draw.floor,
        stages,
    })
}
fn create_depth(
    device: &wgpu::Device,
    width: u32,
    height: u32,
    limits: &wgpu::Limits,
) -> Result<Depth, GpuError> {
    require_limit(
        "depth texture width",
        u64::from(width),
        u64::from(limits.max_texture_dimension_2d),
    )?;
    require_limit(
        "depth texture height",
        u64::from(height),
        u64::from(limits.max_texture_dimension_2d),
    )?;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("level depth"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    Ok(Depth {
        _texture: texture,
        view,
    })
}

/// The level's own intermediate render target (design doc's blending-space decision): always
/// [`LEVEL_COLOR_FORMAT`], resized alongside [`create_depth`].
fn create_color_target(
    device: &wgpu::Device,
    width: u32,
    height: u32,
    limits: &wgpu::Limits,
) -> Result<ColorTarget, GpuError> {
    require_limit(
        "level color target width",
        u64::from(width),
        u64::from(limits.max_texture_dimension_2d),
    )?;
    require_limit(
        "level color target height",
        u64::from(height),
        u64::from(limits.max_texture_dimension_2d),
    )?;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("level color target"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: LEVEL_COLOR_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    Ok(ColorTarget {
        _texture: texture,
        view,
    })
}

fn create_shader_module(device: &wgpu::Device, file_name: &str) -> wgpu::ShaderModule {
    let source = match file_name {
        "base_texture.wgsl" => include_str!("base_texture.wgsl"),
        "lightmap.wgsl" => include_str!("lightmap.wgsl"),
        "stage_lightmap.wgsl" => include_str!("stage_lightmap.wgsl"),
        "reflection.wgsl" => include_str!("reflection.wgsl"),
        other => unreachable!("no such level shader module: {other}"),
    };
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(file_name),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    })
}

fn create_pipeline_layout(device: &wgpu::Device, layouts: &Layouts) -> wgpu::PipelineLayout {
    device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("level base texture"),
        bind_group_layouts: &[&layouts.camera, &layouts.texture, &layouts.draw],
        push_constant_ranges: &[],
    })
}

/// The compiled modules a [`PipelineKey::shader`] can select (M2.5 §1-§3, §5).
struct Shaders<'a> {
    texture: &'a wgpu::ShaderModule,
    folded_lightmap: Option<&'a wgpu::ShaderModule>,
    stage_lightmap: Option<&'a wgpu::ShaderModule>,
    /// Compiled unconditionally (unlike the two above): a `tcGen reflection` material is not
    /// gated on the level having a lightmap atlas.
    reflection: &'a wgpu::ShaderModule,
}

/// Builds one pipeline per distinct key in `keys`, deduplicating (Task B5). Called once at
/// [`GpuLevel::create`] -- unlike pre-M2.5, main pipelines never need rebuilding afterward, since
/// their target format ([`LEVEL_COLOR_FORMAT`]) is constant (design doc's blending-space decision).
fn build_pipelines(
    device: &wgpu::Device,
    pipeline_layout: &wgpu::PipelineLayout,
    shaders: &Shaders<'_>,
    keys: impl IntoIterator<Item = PipelineKey>,
) -> HashMap<PipelineKey, wgpu::RenderPipeline> {
    let mut pipelines = HashMap::new();
    for key in keys {
        pipelines
            .entry(key)
            .or_insert_with(|| create_pipeline_variant(device, shaders, pipeline_layout, key));
    }
    pipelines
}

/// One `(shader, blend, cull, front_face, depth_write, depth_compare)` permutation of the level's
/// main pass (Task B5/M2.5 §1-§3, M2.7 item 1), always targeting the constant
/// [`LEVEL_COLOR_FORMAT`]. Recon `SHADER-RENDER-STATE.md`'s corpus measurement settles
/// `front_face: Cw` and the two-sided (`cull_mode: None`) default for `general/basis`; `key.cull`
/// and `key.front_face` arrive here already resolved per draw by [`effective_cull`]/
/// [`effective_front_face`] -- see their doc comments for how a `Floor::Unassigned` draw's own
/// [`FrontFacePolarity`] picks `key.front_face`, and how an ambiguous one still lands on
/// `CullMode::None` regardless of its material.
fn create_pipeline_variant(
    device: &wgpu::Device,
    shaders: &Shaders<'_>,
    pipeline_layout: &wgpu::PipelineLayout,
    key: PipelineKey,
) -> wgpu::RenderPipeline {
    let shader = match key.shader {
        ShaderKind::Texture => shaders.texture,
        // `Layouts::new`/`shader_kind_for` guarantee these are only ever requested when the level
        // has an atlas, i.e. exactly when `GpuLevel::create` compiles them -- `expect` documents an
        // invariant, not a recoverable data-path condition.
        ShaderKind::FoldedLightmap => shaders
            .folded_lightmap
            .expect("folded-lightmap pipeline requested without a lightmapped level"),
        ShaderKind::StageLightmap => shaders
            .stage_lightmap
            .expect("stage-lightmap pipeline requested without a lightmapped level"),
        ShaderKind::Reflection => shaders.reflection,
    };
    let blend = blend_state(key.blend);
    let cull_mode = match key.cull {
        CullMode::None => None,
        CullMode::Back => Some(wgpu::Face::Back),
        CullMode::Front => Some(wgpu::Face::Front),
    };
    // Design doc §2: `LessEqual`, not `Less`. Multiple stages of one draw share identical
    // fragment depth (same triangle, same interpolated value); every stage after the first has
    // `ZWRITEENABLE` forced off but still depth-TESTS, so a plain `Less` compare would make it
    // impossible for any later stage to ever pass against the depth stage 0 just wrote.
    // Recon-confirmed, not merely a documented assumption: `recon/ANIMATION-AND-COLOR.md` Q5 reads
    // the shader compiler's own back end (`sub_4B2E00` @ `0x4b2e00`) setting the per-stage
    // `D3DRENDERSTATE_ZFUNC` field -- `v22 == 0` (depthFunc unspecified, the overwhelmingly common
    // case) takes `ZFUNC = 4 = D3DCMP_LESSEQUAL` directly, confirming `LessEqual` is the engine's own
    // default-when-unspecified value, not just a D3D7-device-default guess.
    let depth_compare = if key.depth_equal {
        wgpu::CompareFunction::Equal
    } else {
        wgpu::CompareFunction::LessEqual
    };
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("level main pass"),
        layout: Some(pipeline_layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: "vs_main",
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<GpuVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Float32x2, 3 => Float32x3],
            }],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: "fs_main",
            targets: &[Some(wgpu::ColorTargetState {
                format: LEVEL_COLOR_FORMAT,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            // Settled by corpus measurement, not lore: `SHADER-RENDER-STATE.md`'s "Winding
            // convention" section -- a `general/basis` triangle viewed from its own stored-normal
            // outward side is clockwise on screen in this port's actual camera/projection pipeline
            // 99.998% of the time, so `Cw` is front-facing for that geometry, and
            // `effective_front_face` always resolves `general/basis` (`Floor::Numbered`) draws to
            // exactly that. Since M2.7 item 1 this is no longer fixed for the whole render pass:
            // a placed-object (`Floor::Unassigned`) draw's `key.front_face` instead comes from its
            // own per-asset `FrontFacePolarity` vote (`effective_front_face`'s doc comment) -- the
            // recon doc's "Object-mesh winding — second measurement round" found the aggregate
            // 80.4%/19.4% split from `SHADER-RENDER-STATE.md`'s single-pass re-run is actually
            // bimodal per shared-mesh asset, so a per-draw choice is safe where one global value
            // was not.
            front_face: key.front_face,
            cull_mode,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: key.depth_write,
            depth_compare,
            stencil: Default::default(),
            // M2.6: `zbias` (recon Q4) -- see `depth_bias_for`'s own doc comment for the mapping
            // decision.
            bias: depth_bias_for(key.zbias),
        }),
        multisample: Default::default(),
        multiview: None,
        cache: None,
    })
}

/// Rust-side mirror of `present_blit.wgsl`'s `gamma_ramp` (kept for unit testing only -- the
/// shader is what actually runs on every frame). Recovered from raw disassembly of `sub_4ACDA0`
/// @ `0x4acda0` (Hex-Rays' SSE2 rendering of this function is unreliable, per recon
/// `LIGHTING-AND-GAMMA.md` Q2's own caveat): the original's per-entry formula is
/// `clamp(pow(i/255, 1/gamma_clamped) * 65535 - 1, 0, 65535)`, written identically into all three
/// (red/green/blue) 256-entry channel arrays of the `SetGammaRamp` LUT. This function evaluates
/// the same `pow(x, 1/gamma)` shape analytically over a normalized `[0,1]` value instead of
/// building a 256-entry 16-bit LUT (see the shader comment for why), and drops the recovered
/// `-1/65535` additive bias -- far below one 8-bit quantization step, and dropping it is what
/// makes `gamma == 1.0` an exact identity here (the original's own ramp, because of that bias,
/// is not quite).
#[cfg(test)]
fn gamma_ramp(value: f32, gamma: f32) -> f32 {
    value.clamp(0.0, 1.0).powf(1.0 / gamma).clamp(0.0, 1.0)
}

/// The present/blit pass's own uniform (design doc's blending-space decision): whether the caller's
/// real `frame.format` is sRGB, and therefore needs the byte-preserving `gamma_to_linear`
/// pre-correction `present_blit.wgsl` applies before the hardware's automatic sRGB encode-on-store;
/// and `gamma`, the original's `system.video.gamma`-driven `SetGammaRamp` tone curve exponent
/// (recon `LIGHTING-AND-GAMMA.md` Q2, `sub_4ACDA0` @ `0x4acda0` -- see the shader's own file-level
/// comment for the recovered formula), already clamped by [`VideoConfig::gamma`].
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct BlitUniform {
    apply_gamma_to_linear: f32,
    gamma: f32,
    _padding: [f32; 2],
}

fn create_blit_pipeline(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    shader: &wgpu::ShaderModule,
    pipeline_layout: &wgpu::PipelineLayout,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("level present blit"),
        layout: Some(pipeline_layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: "vs_main",
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: "fs_main",
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview: None,
        cache: None,
    })
}

fn create_blit_bind_group(
    device: &wgpu::Device,
    view: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
    uniform: &wgpu::Buffer,
    layout: &wgpu::BindGroupLayout,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("level present blit"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: uniform.as_entire_binding(),
            },
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::assets::MipLevel;
    use vis::algebra::{Matrix3, Point2, Point3};

    // --- `KDR_DEBUG_LIGHTMAP_ONLY` parsing. Pure, so it needs no device and no environment: the
    // env read itself is one `match` in `from_env`. ---

    #[test]
    fn lightmap_debug_parses_its_env_spellings() {
        assert_eq!(LightmapDebug::from_value(""), LightmapDebug::Off);
        assert_eq!(LightmapDebug::from_value("0"), LightmapDebug::Off);
        assert_eq!(LightmapDebug::from_value("off"), LightmapDebug::Off);
        assert_eq!(LightmapDebug::from_value(" RAW "), LightmapDebug::Raw);
        assert_eq!(LightmapDebug::from_value("1"), LightmapDebug::Overbright);
        assert_eq!(LightmapDebug::from_value("yes"), LightmapDebug::Overbright);
    }

    #[test]
    fn lightmap_debug_raw_cancels_the_overbright_exactly() {
        // The shaders compute `base * light * 2`. `Raw`'s 0.5 base is the overbright's neutral
        // point, so the diagnostic shows the atlas texel verbatim; `Overbright`'s 1.0 shows `2 *
        // light`, the term a white surface actually receives. `Off` must stay negative, the
        // sentinel every shader tests against.
        assert_eq!(LightmapDebug::Raw.base_override() * 2.0, 1.0);
        assert_eq!(LightmapDebug::Overbright.base_override(), 1.0);
        assert!(LightmapDebug::Off.base_override() < 0.0);
    }

    // --- Review finding: `mip_level_count` had no bound against what wgpu accepts for a given
    // texture's own dimensions (`bounded_mip_level_count`'s own doc comment). These are pure,
    // GPU-device-independent checks of that bound; `tests/gpu_smoke.rs`'s
    // `a_shipped_mip_chain_deeper_than_the_texture_supports_is_truncated_not_panicked_on` exercises
    // the same fix end to end through a real `wgpu::Device`. ---

    #[test]
    fn bounded_mip_level_count_passes_through_a_request_within_range() {
        // A 512x512 base's own full chain is exactly 10 levels (512, 256, ..., 1): 9 extra levels
        // requested, 9 extra levels used, no diagnostic.
        let (count, diagnostic) = bounded_mip_level_count(512, 512, 9).unwrap();
        assert_eq!(count, 10);
        assert!(diagnostic.is_none());
    }

    #[test]
    fn bounded_mip_level_count_truncates_an_over_declared_dds_style_chain() {
        // The finding's own failing case: a 512x512 base whose shipped chain over-declares to 15
        // total levels (14 extra) -- only 10 are valid for these dimensions.
        let (count, diagnostic) = bounded_mip_level_count(512, 512, 14).unwrap();
        assert_eq!(count, 10);
        assert!(diagnostic.is_some());
    }

    #[test]
    fn bounded_mip_level_count_uses_the_larger_dimension_and_a_single_level_at_1x1() {
        // Non-square: bounded by the LARGER side, since wgpu requires shrinking on the larger axis
        // to eventually reach the point both sides hit 1.
        let (count, _) = bounded_mip_level_count(4, 1024, 20).unwrap();
        assert_eq!(count, 11);
        // A 1x1 base has exactly one valid level; any requested extra level is truncated away.
        let (count, diagnostic) = bounded_mip_level_count(1, 1, 3).unwrap();
        assert_eq!(count, 1);
        assert!(diagnostic.is_some());
    }

    #[test]
    fn validate_texture_rejects_a_shipped_mip_that_does_not_halve_from_level_zero() {
        let texture = DecodedTexture::new(4, 4, vec![200u8; 4 * 4 * 4])
            .unwrap()
            .with_shipped_mips(vec![MipLevel {
                width: 3,
                height: 3,
                rgba: vec![100u8; 3 * 3 * 4],
            }]);
        let error = validate_texture("bad-mip", &texture).unwrap_err();
        assert!(matches!(
            error,
            GpuError::InvalidMipChain {
                level: 1,
                width: 3,
                height: 3,
                expected_width: 2,
                expected_height: 2,
                ..
            }
        ));
    }

    // --- Review finding: `a_shipped_mip_chain_is_preferred_over_a_generated_one_and_uploads_
    // without_validation_errors` (`tests/gpu_smoke.rs`) only asserted "something rendered" and
    // "no wgpu validation error" -- both hold identically whether `mip_upload_levels` actually
    // preferred the shipped chain or (regressed to) always generating one, since a generated chain
    // from a uniform-colour base renders and validates just as cleanly. These are direct,
    // GPU-device-independent checks of what `mip_upload_levels` returns in each of its three cases.
    // ---

    #[test]
    fn mip_upload_levels_prefers_shipped_mips_over_generating_when_present() {
        let shipped = vec![
            MipLevel {
                width: 2,
                height: 2,
                rgba: vec![100u8; 2 * 2 * 4],
            },
            MipLevel {
                width: 1,
                height: 1,
                rgba: vec![50u8; 4],
            },
        ];
        let texture = DecodedTexture::new(4, 4, vec![200u8; 4 * 4 * 4])
            .unwrap()
            .with_shipped_mips(shipped.clone());
        let levels = mip_upload_levels(&texture, false);
        assert_eq!(levels.len(), shipped.len());
        for (level, expected) in levels.iter().zip(shipped.iter()) {
            assert_eq!(level.width, expected.width);
            assert_eq!(level.height, expected.height);
            assert_eq!(level.rgba, expected.rgba);
        }
    }

    #[test]
    fn mip_upload_levels_is_empty_when_nomipmap_even_with_shipped_mips_present() {
        let texture = DecodedTexture::new(4, 4, vec![200u8; 4 * 4 * 4])
            .unwrap()
            .with_shipped_mips(vec![MipLevel {
                width: 2,
                height: 2,
                rgba: vec![100u8; 2 * 2 * 4],
            }]);
        assert!(mip_upload_levels(&texture, true).is_empty());
    }

    #[test]
    fn mip_upload_levels_generates_a_chain_when_nothing_is_shipped() {
        // A uniform-colour base's box-filtered mean is that same colour again, so this also
        // confirms this is a GENERATED level (not, say, an empty/placeholder one): a shipped level
        // in the paired "prefers shipped" test above is a different value (100/50) precisely so the
        // two cases cannot be confused by a reader comparing them.
        let texture = DecodedTexture::new(4, 4, vec![200u8; 4 * 4 * 4]).unwrap();
        assert!(texture.shipped_mips.is_empty());
        let levels = mip_upload_levels(&texture, false);
        // 4x4 -> 2x2, and there it stops: the original's `dwMipMapCount` is
        // `ceil(log2(min(w, h)))` counting the base (`sub_4BF530` @ `0x4BF530`), so a 1x1 level is
        // never created.
        assert_eq!(levels.len(), 1);
        assert_eq!((levels[0].width, levels[0].height), (2, 2));
        assert!(levels[0].rgba.iter().all(|byte| *byte == 200));
    }

    /// The generated chain halves by rounding UP (the original's `sub_4F5870` @ `0x4F5870`) while
    /// wgpu defines mip level N as `max(1, base >> N)`. For a power-of-two texture the two agree
    /// and the whole chain uploads; for a non-power-of-two one they diverge immediately, and
    /// `mip_upload_levels` must stop rather than hand `write_texture` an extent wgpu rejects
    /// (which reaches the uncaptured-error handler and panics the process on the production path).
    #[test]
    fn a_generated_chain_stops_where_it_would_stop_agreeing_with_wgpus_mip_sizes() {
        let power_of_two = DecodedTexture::new(16, 8, vec![200u8; 16 * 8 * 4]).unwrap();
        let levels = mip_upload_levels(&power_of_two, false);
        let sizes: Vec<(u32, u32)> = levels.iter().map(|l| (l.width, l.height)).collect();
        // `min(16, 8) = 8`, so the original's count is `ceil(log2 8) = 3` levels with the base:
        // 16x8, 8x4, 4x2. The chain bottoms out when the SHORTER side reaches 2.
        assert_eq!(sizes, vec![(8, 4), (4, 2)]);
        for (index, (width, height)) in sizes.iter().enumerate() {
            let shift = index as u32 + 1;
            assert_eq!(*width, (16u32 >> shift).max(1));
            assert_eq!(*height, (8u32 >> shift).max(1));
        }
        // 5x3: the generator's first level is 3x2, wgpu's level 1 is 2x1 -- nothing is uploaded
        // beyond the base.
        let odd = DecodedTexture::new(5, 3, vec![200u8; 5 * 3 * 4]).unwrap();
        assert!(mip_upload_levels(&odd, false).is_empty());
    }

    #[test]
    fn merge_rejects_an_invalid_other_texture_reference_without_panicking() {
        let piece = RenderPiece {
            name: "merge-reference".into(),
            positions: vec![
                Point3([0.0, 0.0, 0.0]),
                Point3([1.0, 0.0, 0.0]),
                Point3([0.0, 1.0, 0.0]),
            ],
            normals: Vec::new(),
            tex_coords: vec![Point2([0.0, 0.0]); 3],
            lightmap_uv: Vec::new(),
            indices: vec![0, 1, 2],
            material_name: None,
            world: Matrix3([
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
            ]),
        };
        let valid = PreparedLevel::from_pieces(
            [(
                piece,
                "merge-reference",
                DecodedTexture::checkerboard(),
                [1.0, 1.0],
                MaterialState::default(),
                Floor::Unassigned,
            )],
            Obb3::aabb([0.0; 3], [1.0; 3]),
        )
        .unwrap();
        let mut invalid_other = valid.clone();
        std::sync::Arc::make_mut(&mut invalid_other.draws)[0].texture = 1;

        assert!(matches!(
            valid.merge(invalid_other),
            Err(GpuError::TextureReference {
                texture: 1,
                textures: 1,
                ..
            })
        ));
    }

    /// Particles ride through `merge` the way halos do -- they are placement data, not draws --
    /// and a material index with nothing behind it is refused instead of becoming an out-of-bounds
    /// index in the pass that will read these.
    #[test]
    fn merge_carries_particles_and_validate_rejects_a_dangling_material() {
        let empty = PreparedLevel::from_pieces(
            Vec::<(
                RenderPiece,
                &str,
                DecodedTexture,
                [f32; 2],
                MaterialState,
                Floor,
            )>::new(),
            Obb3::aabb([0.0; 3], [1.0; 3]),
        )
        .unwrap();
        let system = ParticleSystem::from_def(
            &crate::level::effect_table::EffectDef {
                class: "FireEffect".to_owned(),
                material: "fire".to_owned(),
                sound: String::new(),
                sound_moves: false,
                params: ["0.5", "2.0", "0.05", "0.05", "0.04", "1.8"]
                    .iter()
                    .map(|value| (*value).to_owned())
                    .collect(),
                param_keys: Vec::new(),
            },
            [0.0; 3],
            [0.0; 3],
            1.0,
            1,
            0.0,
        )
        .expect("the shipped small_flame row builds");
        let with_particles = empty
            .clone()
            .with_particles(
                vec![PlacedParticles {
                    system_name: "small_flame".to_owned(),
                    system,
                    material: 0,
                }],
                vec![ParticleMaterial {
                    name: "fire".to_owned(),
                    texture: DecodedTexture::checkerboard(),
                    blend: BlendMode::Opaque,
                    alpha_test: None,
                }],
            )
            .expect("a system pointing at a present material is valid");

        // Either way round: the half carrying them wins, since level assembly attaches them once.
        let merged = empty.clone().merge(with_particles.clone()).unwrap();
        assert_eq!(merged.particles, with_particles.particles);
        assert_eq!(merged.particle_materials, with_particles.particle_materials);

        let mut dangling = with_particles;
        dangling.particle_materials = Arc::from(Vec::new());
        assert!(matches!(
            dangling.validate(),
            Err(GpuError::ParticleMaterialReference {
                material: 0,
                materials: 0,
                ..
            })
        ));
    }

    // --- M4.7 review: the whole population (`with_characters`/`merge`/`validate`) had zero unit
    // tests of its own -- `PreparedLevel::with_characters`'s dedup, `merge`'s kind/texture
    // remapping, and all four `GpuError` variants a bad `CharacterKind`/`PlacedCharacterInstance`
    // can trigger were exercised only by whichever real shipped level happened to be well-formed.
    // These need no `wgpu::Device` (every one of these methods is CPU-only), so they run exactly
    // like the particle tests above them. ---

    /// A tiny [`SkinMesh`] with `piece_count` pieces, each with zero vertices and zero bind
    /// records -- valid input (`SkinMesh::build`'s own doc: an unbound vertex, and here a piece
    /// with none at all, is not an error), and everything these tests need: a real
    /// `mesh.pieces().len()` to check a [`CharacterKind`]'s material count against.
    fn tiny_skin_mesh(piece_count: usize) -> Arc<SkinMesh> {
        let pieces = (0..piece_count)
            .map(|index| crate::model::skn2::SkinPiece {
                name: format!("piece_{index}"),
                vertices: Vec::new(),
                indices: Vec::new(),
            })
            .collect();
        let skin = crate::model::skn2::Skin {
            payload_size: 0,
            version: 0x8001,
            pieces,
            skinning: crate::model::skn2::Skinning {
                bucket_counts: [0; 5],
                block_b: [0; 5],
                aux: 0,
                weight_blocks: [Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new()],
                binds: Vec::new(),
            },
        };
        Arc::new(SkinMesh::build(&skin).expect("valid fixture mesh"))
    }

    /// A one-clip pool with a zero-bone `.SKEL` -- nothing in `PreparedLevel`'s own methods ever
    /// samples a clip, so this only needs to be non-empty and valid to construct.
    fn tiny_clip_pool() -> Arc<[Arc<Clip>]> {
        let skel = crate::model::skel::Skel {
            version: 0,
            root: crate::model::skel::Track::default(),
            bones: Vec::new(),
        };
        Arc::from(vec![Arc::new(Clip::from_skel(skel))])
    }

    fn tiny_character(kind: usize) -> PlacedCharacterInstance {
        PlacedCharacterInstance {
            kind,
            clip_pool: tiny_clip_pool(),
            // Empty: nothing in `PreparedLevel`'s own methods reads it either (`tiny_clip_pool`'s
            // own doc), and `EmptyClipPool` is only ever checked against `clip_pool`
            // (`lazy_clip_pool`'s own doc: empty is a legitimate state, not an error).
            lazy_clip_pool: Arc::from(Vec::new()),
            walk_clip_pool: Arc::from(Vec::new()),
            run_clip_pool: Arc::from(Vec::new()),
            turn_clip_pool: Arc::from(Vec::new()),
            shoot_clip_pool: Arc::from(Vec::new()),
            shoot_recoil_clip_pool: Arc::from(Vec::new()),
            hurt_clip_pool: Arc::from(Vec::new()),
            fall_clip_pool: Arc::from(Vec::new()),
            death_clip_pool: Arc::from(Vec::new()),
            position: [1.0, 2.0, 3.0],
            facing_degrees: 90.0,
            rng_seed: 7,
            held_kind: None,
        }
    }

    fn empty_prepared_level() -> PreparedLevel {
        PreparedLevel::from_pieces(
            Vec::<(
                RenderPiece,
                &str,
                DecodedTexture,
                [f32; 2],
                MaterialState,
                Floor,
            )>::new(),
            Obb3::aabb([0.0; 3], [1.0; 3]),
        )
        .unwrap()
    }

    #[test]
    fn with_characters_dedupes_a_texture_two_kinds_share_into_one_pool_slot() {
        let kinds = vec![
            CharacterKindInput {
                mesh: tiny_skin_mesh(1),
                materials: vec![CharacterKindMaterialInput {
                    texture_key: "characters/head.tga".to_owned(),
                    texture: DecodedTexture::checkerboard(),
                    blend: BlendMode::Opaque,
                    alpha_test: None,
                }],
            },
            CharacterKindInput {
                mesh: tiny_skin_mesh(1),
                // Same normalized texture key as the first kind (mirrors the module doc's
                // `hacker_head_shad`/`hacker_eye_shad` case) -- both must resolve to the SAME
                // `textures` index, not two copies of the same bytes.
                materials: vec![CharacterKindMaterialInput {
                    texture_key: "Characters/Head.tga".to_owned(),
                    texture: DecodedTexture::checkerboard(),
                    blend: BlendMode::Opaque,
                    alpha_test: None,
                }],
            },
        ];
        let characters = vec![tiny_character(0), tiny_character(1)];
        let prepared = empty_prepared_level()
            .with_characters(kinds, characters)
            .expect("two kinds sharing one texture key is valid");

        assert_eq!(prepared.character_kinds.len(), 2);
        assert_eq!(prepared.characters.len(), 2);
        assert_eq!(
            prepared.textures.len(),
            1,
            "both kinds' materials name the same normalized key, so they must dedupe into one \
             pooled texture, the same pool `PreparedLevel`'s own draws share (module doc)"
        );
        assert_eq!(
            prepared.character_kinds[0].materials[0].texture,
            prepared.character_kinds[1].materials[0].texture,
            "both kinds' one material must point at the SAME texture index after dedup"
        );
    }

    /// M4.7 review (GPU-memory regression, `oracle/KNOWN_DIVERGENCES.md`'s M4.6 entry correction):
    /// `GpuLevel::create`'s texture-upload loop only skips a pool entry's full GPU upload when
    /// NOTHING in `sampled_by_draws` names it -- this pins the pure helper that decision is built
    /// on, independent of any `wgpu::Device`. One ordinary draw samples texture 0
    /// (`"wall.tga"`); a character kind's one material names a DIFFERENT texture (`"skin.tga"`)
    /// that no draw ever samples, in miniature the same shape `h_house`'s real 34 unsampled
    /// entries have.
    #[test]
    fn texture_indices_sampled_by_draws_excludes_character_only_pool_entries() {
        let piece = RenderPiece {
            name: "wall".into(),
            positions: vec![
                Point3([0.0, 0.0, 0.0]),
                Point3([1.0, 0.0, 0.0]),
                Point3([0.0, 1.0, 0.0]),
            ],
            normals: Vec::new(),
            tex_coords: vec![Point2([0.0, 0.0]); 3],
            lightmap_uv: Vec::new(),
            indices: vec![0, 1, 2],
            material_name: None,
            world: Matrix3([
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
            ]),
        };
        let prepared = PreparedLevel::from_pieces(
            [(
                piece,
                "wall.tga",
                DecodedTexture::checkerboard(),
                [1.0, 1.0],
                MaterialState::default(),
                Floor::Unassigned,
            )],
            Obb3::aabb([0.0; 3], [1.0; 3]),
        )
        .unwrap()
        .with_characters(
            vec![CharacterKindInput {
                mesh: tiny_skin_mesh(1),
                materials: vec![CharacterKindMaterialInput {
                    texture_key: "skin.tga".to_owned(),
                    texture: DecodedTexture::checkerboard(),
                    blend: BlendMode::Opaque,
                    alpha_test: None,
                }],
            }],
            vec![tiny_character(0)],
        )
        .expect("a draw's own texture plus an unrelated character texture is valid");

        assert_eq!(
            prepared.textures.len(),
            2,
            "\"wall.tga\" and \"skin.tga\" are distinct keys, so both get their own pool slot"
        );
        let sampled = texture_indices_sampled_by_draws(&prepared.draws);
        assert_eq!(
            sampled,
            [0].into_iter().collect(),
            "only index 0 (\"wall.tga\", the draw's own texture) is sampled by any draw -- index \
             1 (\"skin.tga\") is a character-only pool entry no draw ever references, and must be \
             excluded so `GpuLevel::create` skips its full GPU upload"
        );
    }

    /// A held prop (M4 phase B) is an ordinary entry of the SAME `character_kinds` list, so
    /// [`PreparedLevel::with_characters`] must offset `held_kind` exactly the way it offsets
    /// `kind`. Mutation coverage: dropping the `held_kind` offset leaves the second half's armed
    /// body pointing at the FIRST half's kind 0 -- a real weapon mesh, just the wrong one, which no
    /// existing count- or validity-based assertion can see.
    #[test]
    fn with_characters_offsets_held_kind_the_same_way_it_offsets_kind() {
        let kind_input = |key: &str| CharacterKindInput {
            mesh: tiny_skin_mesh(1),
            materials: vec![CharacterKindMaterialInput {
                texture_key: key.to_owned(),
                texture: DecodedTexture::checkerboard(),
                blend: BlendMode::Opaque,
                alpha_test: None,
            }],
        };
        let first = empty_prepared_level()
            .with_characters(
                vec![kind_input("body_a.tga"), kind_input("prop_a.tga")],
                vec![PlacedCharacterInstance {
                    held_kind: Some(1),
                    ..tiny_character(0)
                }],
            )
            .expect("one armed body over its own two kinds is valid");
        let both = first
            .with_characters(
                vec![kind_input("body_b.tga"), kind_input("prop_b.tga")],
                vec![PlacedCharacterInstance {
                    held_kind: Some(1),
                    ..tiny_character(0)
                }],
            )
            .expect("a second population attaches onto the first");

        assert_eq!(both.character_kinds.len(), 4);
        assert_eq!(both.characters[0].kind, 0);
        assert_eq!(both.characters[0].held_kind, Some(1));
        assert_eq!(both.characters[1].kind, 2);
        assert_eq!(
            both.characters[1].held_kind,
            Some(3),
            "the second call's `held_kind` names ITS OWN kind 1, which is combined kind 3"
        );
    }

    /// `validate` rejects a `held_kind` past the end of the kind list, for the same reason it
    /// rejects an out-of-range `kind`: struct-update syntax and `merge` can both produce one, and
    /// it would be an out-of-bounds index inside `SkinPass` rather than a diagnosable error.
    #[test]
    fn validate_rejects_a_held_kind_index_nothing_backs() {
        let error = empty_prepared_level()
            .with_characters(
                vec![CharacterKindInput {
                    mesh: tiny_skin_mesh(1),
                    materials: vec![CharacterKindMaterialInput {
                        texture_key: "body.tga".to_owned(),
                        texture: DecodedTexture::checkerboard(),
                        blend: BlendMode::Opaque,
                        alpha_test: None,
                    }],
                }],
                vec![PlacedCharacterInstance {
                    held_kind: Some(7),
                    ..tiny_character(0)
                }],
            )
            .expect_err("a held prop naming kind 7 of a one-kind level must not validate");
        assert_eq!(
            error,
            GpuError::CharacterKindReference {
                character: 0,
                kind: 7,
                kinds: 1,
            }
        );
    }

    #[test]
    fn merge_combines_both_halves_populations_and_remaps_kind_and_texture_indices() {
        let left = empty_prepared_level()
            .with_characters(
                vec![CharacterKindInput {
                    mesh: tiny_skin_mesh(1),
                    materials: vec![CharacterKindMaterialInput {
                        texture_key: "shared.tga".to_owned(),
                        texture: DecodedTexture::checkerboard(),
                        blend: BlendMode::Opaque,
                        alpha_test: None,
                    }],
                }],
                vec![tiny_character(0)],
            )
            .expect("left half is valid on its own");
        let right = empty_prepared_level()
            .with_characters(
                vec![CharacterKindInput {
                    // Same normalized key as `left`'s one kind -- `merge` must remap this into the
                    // SAME combined texture index as `left`'s, not a second copy.
                    mesh: tiny_skin_mesh(1),
                    materials: vec![CharacterKindMaterialInput {
                        texture_key: "shared.tga".to_owned(),
                        texture: DecodedTexture::checkerboard(),
                        blend: BlendMode::Opaque,
                        alpha_test: None,
                    }],
                }],
                vec![tiny_character(0)],
            )
            .expect("right half is valid on its own");

        let merged = left.merge(right).expect("both halves merge cleanly");

        assert_eq!(
            merged.character_kinds.len(),
            2,
            "merge combines BOTH halves' populations (module doc), unlike halos/particles' \
             whichever-side-has-one-wins rule"
        );
        assert_eq!(merged.characters.len(), 2);
        assert_eq!(
            merged.characters[0].kind, 0,
            "the left half's own character kept its original kind index"
        );
        assert_eq!(
            merged.characters[1].kind, 1,
            "the right half's character's kind index is offset by the left half's kind count \
             (1), landing on the right half's own (remapped) kind entry"
        );
        assert_eq!(
            merged.textures.len(),
            1,
            "both halves' one kind names the same normalized texture key, so merge's texture \
             `remap` must fold them into one pooled entry, not two"
        );
        assert_eq!(
            merged.character_kinds[0].materials[0].texture,
            merged.character_kinds[1].materials[0].texture,
            "both kinds' material must reference the SAME (remapped) texture index post-merge"
        );
        assert!(merged.validate().is_ok());
    }

    #[test]
    fn validate_rejects_a_character_kind_whose_material_count_disagrees_with_its_mesh() {
        let mut prepared = empty_prepared_level();
        // Two mesh pieces, only one material -- `with_characters`/`load_population` always build
        // these parallel; only a hand-assembled (or `merge`-derived) mismatch can produce this.
        prepared.character_kinds = Arc::from(vec![CharacterKind {
            mesh: tiny_skin_mesh(2),
            materials: vec![SkinPieceMaterial {
                texture: 0,
                blend: BlendMode::Opaque,
                alpha_test: None,
            }],
        }]);
        prepared.textures = Arc::from(vec![DecodedTexture::checkerboard()]);
        prepared.texture_keys = Arc::from(vec!["checker".to_owned()]);

        assert!(matches!(
            prepared.validate(),
            Err(GpuError::CharacterKindMaterialCount {
                kind: 0,
                pieces: 2,
                materials: 1,
            })
        ));
    }

    #[test]
    fn validate_rejects_a_character_kind_material_naming_a_missing_texture() {
        let mut prepared = empty_prepared_level();
        prepared.character_kinds = Arc::from(vec![CharacterKind {
            mesh: tiny_skin_mesh(1),
            materials: vec![SkinPieceMaterial {
                // `prepared.textures` is empty -- index 0 names nothing.
                texture: 0,
                blend: BlendMode::Opaque,
                alpha_test: None,
            }],
        }]);

        assert!(matches!(
            prepared.validate(),
            Err(GpuError::CharacterTextureReference {
                kind: 0,
                texture: 0,
                textures: 0,
            })
        ));
    }

    #[test]
    fn validate_rejects_a_character_naming_a_missing_kind() {
        let mut prepared = empty_prepared_level();
        // `prepared.character_kinds` is empty -- kind index 0 names nothing.
        prepared.characters = Arc::from(vec![tiny_character(0)]);

        assert!(matches!(
            prepared.validate(),
            Err(GpuError::CharacterKindReference {
                character: 0,
                kind: 0,
                kinds: 0,
            })
        ));
    }

    #[test]
    fn validate_rejects_a_character_with_an_empty_clip_pool() {
        let mut prepared = empty_prepared_level();
        prepared.character_kinds = Arc::from(vec![CharacterKind {
            mesh: tiny_skin_mesh(0),
            materials: Vec::new(),
        }]);
        let mut character = tiny_character(0);
        character.clip_pool = Arc::from(Vec::<Arc<Clip>>::new());
        prepared.characters = Arc::from(vec![character]);

        assert!(matches!(
            prepared.validate(),
            Err(GpuError::EmptyClipPool { character: 0 })
        ));
    }

    /// Mutation coverage (M4.7 review, part 5(d) of the follow-up task): `render` used to submit
    /// opaque -> population -> transparent as three separate inline blocks, and a mutation moving
    /// the population block after the transparent one (reintroducing the M4.5 "a body always wins
    /// against a window pane" bug) left every existing test green -- nothing exercised the ORDER,
    /// only individual pass outputs. `render` now drives this literal array, so this is a direct,
    /// GPU-device-free check of the real submission order rather than a pixel-level capture.
    #[test]
    fn submission_order_draws_the_population_between_the_opaque_and_transparent_buckets() {
        assert_eq!(
            SUBMISSION_ORDER,
            [
                SubmissionGroup::Opaque,
                SubmissionGroup::Population,
                SubmissionGroup::Transparent,
            ]
        );
    }

    #[test]
    fn validate_texture_accepts_shipped_mips_that_repeat_1x1_past_the_natural_chain_depth() {
        // The exact shape an over-declared DDS `dwMipMapCount` produces (dds.rs floors every
        // dimension at 1 rather than stopping the chain): this is legitimate per-mip data and must
        // NOT be rejected by `validate_texture` -- only `bounded_mip_level_count` (a separate,
        // narrower fix) truncates how many of these actually get uploaded.
        let texture = DecodedTexture::new(4, 4, vec![200u8; 4 * 4 * 4])
            .unwrap()
            .with_shipped_mips(vec![
                MipLevel {
                    width: 2,
                    height: 2,
                    rgba: vec![150u8; 2 * 2 * 4],
                },
                MipLevel {
                    width: 1,
                    height: 1,
                    rgba: vec![100u8; 4],
                },
                MipLevel {
                    width: 1,
                    height: 1,
                    rgba: vec![100u8; 4],
                },
            ]);
        assert!(validate_texture("repeating-1x1", &texture).is_ok());
    }

    // --- `gamma_ramp` (recon `LIGHTING-AND-GAMMA.md` Q2, `sub_4ACDA0` @ `0x4acda0`): hand-computed
    // against the recovered formula `pow(x, 1/gamma)`, dropping the original's `-1/65535` LUT bias
    // (documented divergence, see `gamma_ramp`'s own doc comment). Every expected value below is
    // computed from that formula by hand, not copied from the implementation. ---

    #[test]
    fn gamma_ramp_is_an_exact_identity_at_gamma_one() {
        // exponent = 1/1.0 = 1.0, so pow(x, 1.0) == x for every x -- exact, not approximate,
        // because this implementation drops the original LUT's `-1/65535` bias (see doc comment).
        for x in [0.0_f32, 0.1, 0.25, 0.5, 0.75, 0.9, 1.0] {
            assert_eq!(gamma_ramp(x, 1.0), x);
        }
    }

    #[test]
    fn gamma_ramp_default_0_8_darkens_midtones_not_brightens() {
        // Default `system.video.gamma = 0.8` (sub_48FFC0("system.video.gamma", 1061997773)).
        // exponent = 1/0.8 = 1.25. At x=0.5: 0.5^1.25 = exp(1.25 * ln(0.5)) = exp(-0.8664..) =
        // 0.42045..., which is LESS than 0.5 -- the default curve darkens midtones, the opposite
        // of a naive `x^gamma` (gamma<1 brightens) reading of the recon summary. This is the one
        // fact the task explicitly required verifying from the raw disassembly rather than
        // reasoning about it, since getting the sign wrong makes the "too dark" symptom worse.
        let got = gamma_ramp(0.5, 0.8);
        let expected = 0.5_f32.powf(1.0 / 0.8);
        assert!((got - expected).abs() < 1e-6);
        assert!(expected < 0.5, "expected darkening, got {expected}");
    }

    #[test]
    fn gamma_ramp_matches_hand_computed_values_at_both_clamp_bounds() {
        // GAMMA_MIN = 0.5 -> exponent = 1/0.5 = 2.0 -> pow(x, 2.0) = x*x. At x=0.5: 0.25.
        assert!((gamma_ramp(0.5, 0.5) - 0.25).abs() < 1e-6);
        // GAMMA_MAX = 6.0 -> exponent = 1/6.0 ~= 0.16667. At x=0.5:
        // 0.5^(1/6) = exp((1/6) * ln(0.5)) = exp(-0.115524..) = 0.890899...
        let got = gamma_ramp(0.5, 6.0);
        let expected = 0.890_899_5_f32;
        assert!(
            (got - expected).abs() < 1e-5,
            "got {got}, expected {expected}"
        );
    }

    #[test]
    fn gamma_ramp_endpoints_are_fixed_for_every_gamma() {
        // pow(0, anything positive) == 0 and pow(1, anything) == 1 -- both channel endpoints are
        // gamma-invariant, so black stays black and white stays white at every exponent.
        for gamma in [0.5_f32, 0.8, 1.0, 2.0, 6.0] {
            assert_eq!(gamma_ramp(0.0, gamma), 0.0);
            assert_eq!(gamma_ramp(1.0, gamma), 1.0);
        }
    }
}
