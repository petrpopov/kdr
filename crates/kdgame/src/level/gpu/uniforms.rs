//! Униформы и GPU-описания: камера, отрисовка, текстура, цель, ключ конвейера, вид шейдера.

use super::*;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct CameraUniform {
    pub(super) view_projection: [f32; 16],
    /// The camera's own view matrix, without the projection (Task 6/§5): `reflection.wgsl` needs
    /// view space separately from clip space to derive its `tcGen reflection` UV, and this is
    /// where it reads it from. Every other level shader ignores the extra 64 bytes -- each WGSL
    /// module only declares the `CameraUniform` fields it actually reads (`base_texture.wgsl`,
    /// `lightmap.wgsl`, and `stage_lightmap.wgsl` all still declare just `view_projection`).
    pub(super) view: [f32; 16],
    /// Diagnostic only ([`LightmapDebug`], `KDR_DEBUG_LIGHTMAP_ONLY`): when non-negative, every
    /// base-texture sample is REPLACED by this constant grey, so what survives to the framebuffer
    /// is the baked lightmap term alone. `-1.0` (the default) leaves every shader untouched.
    pub(super) debug_base_override: f32,
    /// Explicit tail padding to a 16-byte multiple; WGSL's uniform layout rules require it and
    /// `bytemuck::Pod` requires the Rust struct to have no implicit gaps.
    pub(super) _padding: [f32; 3],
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

    pub(super) fn from_value(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "" | "0" | "off" | "false" => Self::Off,
            "raw" => Self::Raw,
            _ => Self::Overbright,
        }
    }

    /// What the shaders read as `CameraUniform::debug_base_override`.
    pub(super) fn base_override(self) -> f32 {
        match self {
            Self::Off => -1.0,
            Self::Overbright => 1.0,
            Self::Raw => 0.5,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct DrawUniform {
    pub(super) model: [f32; 16],
    pub(super) uv_scale: [f32; 2],
    /// Fragment discards when `alpha <= alpha_ref`; `-1.0` disables the test (design doc §3).
    pub(super) alpha_ref: f32,
    /// `1.0` multiplies in the sampled lightmap texel as before; `0.0` substitutes the neutral
    /// gamma-space value `0.5` instead, which the lightmap shader's `base * light * 2` formula
    /// reproduces as exactly `base` (design doc §4 -- a `nolightmap` material without a second
    /// pipeline permutation). Ignored by the non-lightmapped pipeline.
    pub(super) lightmap_enable: f32,
    /// Dynamic `tcMod rotate`/`scroll`, composed into one matrix (recon Q3) and applied to
    /// the already-`uv_scale`-scaled UV; the identity matrix for a stage with no dynamic `tcMod`.
    /// Embedded as a full `mat4x4` (matching `model`'s own representation) rather than a WGSL
    /// `mat3x3` purely to avoid that type's std140 column-padding subtleties -- the shader only
    /// ever reads `.xy` back out of a `vec4(uv, 0.0, 1.0)` transform. Appended AFTER
    /// `lightmap_enable` (not inserted earlier) so `lightmap.wgsl`'s pre-M2.6 `DrawUniform`
    /// declaration -- which only reads the first four fields -- keeps compiling unchanged against
    /// the same buffer.
    pub(super) tex_transform: [f32; 16],
    /// `rgbGen`/`alphaGen wave`'s per-draw grayscale-plus-alpha tint (recon Q1), multiplied
    /// onto the sampled texel in the fragment shader; `[1.0, 1.0, 1.0, 1.0]` (a no-op multiply,
    /// equivalent to the original's `COLOROP/ALPHAOP = SELECTARG1`) for a stage with no wave
    /// `rgbGen`/`alphaGen`.
    pub(super) color_multiplier: [f32; 4],
}

/// The identity 4x4, used both for `DrawUniform::model` fallbacks elsewhere in this module and as
/// [`DrawUniform::tex_transform`]'s default for a non-animated stage.
pub(super) const IDENTITY_MAT4: [f32; 16] = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

/// One resolved GPU-ready stage of a [`GpuDraw`], mirroring [`PreparedStage`] with its own
/// pipeline, texture reference, and per-stage uniform bind group (M2.5 design doc §2 -- "one draw
/// per stage").
pub(super) struct GpuStageDraw {
    /// Index into [`GpuLevel::textures`]. For a [`StageSource::Lightmap`] stage this is an
    /// arbitrary valid texture of the SAME draw (its bind group carries the atlas regardless of
    /// which base texture it is, per [`StageSource`]'s doc comment) -- concretely, the owning
    /// [`PreparedDraw`]'s own [`PreparedDraw::texture`].
    pub(super) texture: usize,
    /// Which of that texture's two bind-group variants to use (design doc §4): `true` picks the
    /// clamp-to-edge sampler, `false` the repeat sampler. Meaningless for a
    /// [`StageSource::Lightmap`] stage (the atlas always uses its own dedicated clamp sampler
    /// regardless of this flag).
    pub(super) clamp: bool,
    /// Precomputed once (Task B5/M2.5 §2); looked up in [`GpuLevel::pipelines`] every frame
    /// instead of recomputed.
    pub(super) pipeline_key: PipelineKey,
    /// Every draw's uniform is written once at creation and never again, EXCEPT a [`Floor::Sky`]
    /// draw's: [`GpuLevel::render`] rewrites just its `model` field here every frame so the cube
    /// stays centered on the current camera position (`Floor::Sky`'s own doc comment).
    pub(super) uniform: wgpu::Buffer,
    pub(super) bind_group: wgpu::BindGroup,
}

pub(super) struct GpuDraw {
    pub(super) vertex: wgpu::Buffer,
    pub(super) index: wgpu::Buffer,
    pub(super) indices: u32,
    /// Every stage this draw executes, in order, over the same vertex/index buffers (design doc
    /// §2). Always at least one entry.
    pub(super) stages: Vec<GpuStageDraw>,
    /// Whether this draw belongs in the back-to-front transparent pass rather than the
    /// material-grouped opaque pass (Task B6): a real alpha blend on ANY stage, or an explicit
    /// `surfaceparam trans`.
    pub(super) transparent: bool,
    /// Which floor this draw belongs to, filtered against [`FloorVisibility`] every frame.
    pub(super) floor: Floor,
}

/// A decoded texture's two GPU bind-group variants (design doc §4): identical texture view and
/// (when the level has an atlas) identical atlas view/sampler, differing only in which sampler is
/// bound for the base texture itself -- repeat (`map`) or clamp-to-edge (`clampmap`). Building both
/// up front avoids a pipeline permutation for what design doc §4 calls "a per-stage sampler
/// selection, not a pipeline permutation."
pub(super) struct GpuTexture {
    pub(super) _texture: wgpu::Texture,
    pub(super) wrap_bind_group: wgpu::BindGroup,
    pub(super) clamp_bind_group: wgpu::BindGroup,
}

pub(super) struct Depth {
    pub(super) _texture: wgpu::Texture,
    pub(super) view: wgpu::TextureView,
}

/// The level's own fixed-format intermediate render target (design doc's blending-space decision):
/// every per-material/per-stage draw renders here, in [`LEVEL_COLOR_FORMAT`], regardless of what
/// format the caller's real surface (`frame.format`) uses. [`GpuLevel::render`] resolves this into
/// `frame.color` with a final full-screen blit, byte-preserving even when `frame.format` is sRGB
/// (see `present_blit.wgsl`).
pub(super) struct ColorTarget {
    pub(super) _texture: wgpu::Texture,
    pub(super) view: wgpu::TextureView,
}

/// Which compiled shader module a [`PipelineKey`] selects (M2.5 design doc §1-§3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum ShaderKind {
    /// Single-texture pass-through (`base_texture.wgsl`): the untouched M2/M2.2 no-lightmap draw,
    /// and every ordinary named-texture stage of a general M2.5 multipass draw.
    Texture,
    /// 's folded base+lightmap 2x-overbright multiply (`lightmap.wgsl`) -- the legacy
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
/// render pass anymore; see [`effective_front_face`]. `zbias` joins the key here rather
/// than as a per-draw uniform, since [`wgpu::DepthStencilState::bias`] is itself a pipeline-time
/// property in wgpu, matching the original's own `SetRenderState(D3DRENDERSTATE_ZBIAS, ...)` --
/// see [`depth_bias_for`] for the port's documented mapping decision (recon Q4: the original
/// delegates the actual out-of-spec `-1` value's meaning to the D3D7 driver).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct PipelineKey {
    pub(super) shader: ShaderKind,
    pub(super) blend: PipelineBlend,
    pub(super) cull: CullMode,
    pub(super) front_face: wgpu::FrontFace,
    pub(super) depth_write: bool,
    pub(super) depth_equal: bool,
    pub(super) zbias: Option<i32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum PipelineBlend {
    Opaque,
    Blend {
        source: BlendFactor,
        destination: BlendFactor,
    },
}
