//! Типы подготовленного уровня: цвета, вершина, этажи, стадии, `PreparedDraw`, `PreparedLevel`.

use super::*;

/// Блок D: сколько спрайтов на КАЖДЫЙ материал резервирует проход событийных эффектов.
///
/// Самая крупная шипнутая партикль-система взрыва даёт `MaxPartNum=50 * density + 10` = 60
/// частиц, но одним материалом рисуется не больше нескольких эффектов одновременно. 2048
/// спрайтов — это 12288 вершин по 36 байт = 442 КБ на материал, а материалов во всей таблице
/// `3DEffects.txt` ровно 7. живых эффектов менеджер больше НЕ ограничивает (как и
/// оригинал), поэтому при насыщенной сцене этот пул — единственный ресурсный предел, и
/// переполнение обрезает ТОЛЬКО спрайты кадра (`ParticlePass::update`), не роняя ничего и не
/// трогая логическое время попадания/огня.
pub(super) const EVENT_SPRITE_RESERVE: usize = 2048;

/// Dark navy background clear. Before this milestone the main pass wrote directly into an
/// `Rgba8UnormSrgb` target, so `wgpu::LoadOp::Clear`'s components were interpreted as LINEAR and
/// hardware-encoded to gamma on store; `7/11/19` there stored gamma bytes of roughly `46/59/77`
/// (`x -> 1.055*x^(1/2.4)-0.055` applied to `7/255` etc.). The main pass now writes directly into
/// gamma-encoded bytes ([`LEVEL_COLOR_FORMAT`] is non-sRGB, design doc's blending-space decision),
/// so the clear value IS the stored byte -- these are that same previously-implicit gamma byte
/// triple, spelled out explicitly, so the visible background does not shift as an unplanned side
/// effect of the format change.
pub(super) const CLEAR_COLOR: wgpu::Color = wgpu::Color {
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
pub(super) const CURTAIN_COLOR: wgpu::Color = wgpu::Color {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 1.0,
};

/// The level's own fixed intermediate render-target format (design doc's blending-space decision):
/// non-sRGB, gamma-encoded colour throughout, matching the original's 8-bit D3D7 fixed-function
/// blending. Every main-pass pipeline targets this constant regardless of the caller's real surface
/// format (`frame.format`); [`GpuLevel::render`] resolves the difference with a final blit.
pub(super) const LEVEL_COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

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

/// Which floor a draw's geometry belongs to.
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
    /// **The default, and a level really does open this way** (`PLAN.md` F6). The state lives in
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
    /// `rgbGen` (recon `ANIMATION-AND-COLOR.md` Q1/Q2). [`RgbGen::Wave`] is evaluated on the
    /// CPU once per draw per frame ([`GpuLevel::render`]) into [`DrawUniform::color_multiplier`];
    /// [`RgbGen::Vertex`] renders identically to [`RgbGen::None`] (the `+24` `general/basis` field
    /// measurement did not support wiring it to a real per-vertex color -- see
    /// `oracle/KNOWN_DIVERGENCES.md`).
    pub rgb_gen: RgbGen,
    /// `alphaGen`. See [`Self::rgb_gen`]'s doc comment.
    pub alpha_gen: AlphaGen,
    /// Dynamic `tcMod rotate`/`scroll` entries, in source order (recon Q3). Composed into a
    /// texture transform matrix on the CPU once per draw per frame; empty (the identity transform)
    /// for a stage with no dynamic `tcMod` at all -- most stages.
    pub tcmod: Vec<TcModEntry>,
    /// `zbias`'s literal value, copied verbatim (recon Q4). Joins [`PipelineKey`] as a depth-
    /// bias pipeline state; see [`depth_bias_for`] for the port's documented mapping decision.
    pub zbias: Option<i32>,
}

impl PreparedStage {
    /// Whether this stage's [`DrawUniform`] needs recomputing every frame from the current game
    /// clock: a wave-driven `rgbGen`/`alphaGen`, or any dynamic `tcMod`. [`RgbGen::Vertex`]/
    /// [`AlphaGen::Vertex`] and `zbias` do NOT require a per-frame uniform rewrite (vertex color is
    /// static per-vertex GPU data were it wired up, and `zbias` is a pipeline-time depth-bias
    /// state, not a per-draw uniform).
    pub(super) fn has_per_frame_animation(&self) -> bool {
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
    /// `rgbGen`: see [`PreparedStage::rgb_gen`].
    pub rgb_gen: RgbGen,
    /// `alphaGen`: see [`PreparedStage::alpha_gen`].
    pub alpha_gen: AlphaGen,
    /// Dynamic `tcMod` entries: see [`PreparedStage::tcmod`].
    pub tcmod: Vec<TcModEntry>,
    /// `zbias`: see [`PreparedStage::zbias`].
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
    /// (сток ВЗ): u32 — `general/basis` pd_5floor несёт 74272 вершины, u16-индекс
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
    /// The material-level state: `cull`/`surfaceparam` flags, consumed by [`GpuLevel`] for
    /// every stage of this draw (design doc §1 -- `MaterialState` is not duplicated per stage).
    /// Its `blend`/`alpha_test`/`depth_*` fields mirror [`Self::stages`]`[0]` for a single-stage
    /// material (the M2/M2.2 selected-stage result); a multi-stage draw's actual per-stage
    /// blend/alpha/depth state lives in [`Self::stages`], not here.
    pub state: MaterialState,
    /// Mean of the piece's local-space (pre-`model`) vertex positions, computed once here.
    /// [`GpuLevel::render`] transforms it by `model` every frame to sort the transparent bucket
    /// back-to-front against the current camera position (design doc §6/Task B6).
    pub centroid: [f32; 3],
    /// Which floor this draw belongs to, consumed by [`GpuLevel::render`] to filter draws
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
    /// Every distinct skin+material set the level's population needs, deduplicated so that
    /// several bodies sharing one `.SKIN` (or a `.SKIN` whose own pieces reuse one texture --
    /// `hacker_head_shad`/`hacker_eye_shad` both sampling `head.tga`) share ONE mesh/material set
    /// instead of each body carrying its own copy (`oracle/KNOWN_DIVERGENCES.md`'s M4.6 entry).
    /// [`Self::characters`] indexes into this. Empty when the level places nobody, or nobody's
    /// data resolved -- tolerated exactly like a missing halo or particle system.
    pub character_kinds: Arc<[CharacterKind]>,
    /// Every placed, animated body the level's population resolved
    /// (`crate::logic::spawn_runtime::populate`, see `crate::level::scene::load_population`).
    /// Empty under the same conditions as [`Self::character_kinds`].
    pub characters: Arc<[PlacedCharacterInstance]>,
    /// The `person_simple_shadow` material (`Shaders.sys/shaders.shader`) every placed character's
    /// shadow draws with (`level/shadow_pass.rs`). Like [`Self::halo_material`], `None` whenever
    /// there is nothing to attach it to (an empty [`Self::characters`]) or the material/texture did
    /// not resolve -- a level then renders its population with no shadows rather than failing to
    /// load.
    pub shadow_material: Option<Arc<ShadowMaterial>>,
    /// The level's four tactical hex overlay materials (`level/grid_pass.rs`). Engine-wide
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
