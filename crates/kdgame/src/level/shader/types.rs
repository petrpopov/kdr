//! Типы шейдерного файла: определения, стадии, режимы смешивания, состояние материала, ошибки.

use super::*;

pub(super) const MAX_TOKENS: usize = 262_144;

pub(super) const MAX_TOKEN_BYTES: usize = 16_384;

pub(super) const MAX_SOURCE_BYTES: usize = 64 * 1024 * 1024;

pub(super) const MAX_DEFINITIONS: usize = 32_768;

pub(super) const MAX_STAGES_PER_DEFINITION: usize = 4_096;

pub(super) const MAX_DIRECTIVES_PER_BLOCK: usize = 65_536;

/// A parsed shader source file. Definitions remain in source order, including
/// duplicate ASCII-case-insensitive names.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShaderFile {
    pub definitions: Vec<ShaderDef>,
    /// Nonfatal deterministic repairs applied to malformed source data.
    pub diagnostics: Vec<ShaderDiagnostic>,
}

/// One named shader material definition.
#[derive(Clone, Debug, PartialEq)]
pub struct ShaderDef {
    /// Original spelling from the source file.
    pub name: String,
    /// Directives outside of a texture stage, preserved verbatim.
    pub directives: Vec<Directive>,
    pub stages: Vec<ShaderStage>,
}

/// One braced texture stage within a [`ShaderDef`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShaderStage {
    pub directives: Vec<Directive>,
}

/// A directive with its original keyword and decoded argument values.
#[derive(Clone, Debug, PartialEq)]
pub struct Directive {
    pub name: String,
    pub arguments: Vec<String>,
}

/// The subset of a selected shader material currently needed by the renderer.
#[derive(Clone, Debug, PartialEq)]
pub struct BaseMaterial {
    pub texture: String,
    pub uv_scale: [f32; 2],
    /// `nomipmap` (M2.7 item 2): upload a single mip level for this texture instead of a full
    /// chain, honored by `gpu.rs`'s texture upload.
    pub no_mipmap: bool,
    /// `nopicmip` (M2.7 item 2): a texture-detail-reduction setting recorded here because it is
    /// read from the same stage directive, but this port has no equivalent knob -- parsed and
    /// deliberately inert, never consulted by `gpu.rs`.
    pub no_picmip: bool,
}

/// What a [`RenderStage`] samples: a named texture, or the level's baked lightmap atlas (design
/// doc §3 -- `$lightmap` is an ordinary stage, not a bespoke pipeline).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StageTexture {
    Map(String),
    Lightmap,
}

/// Per-stage `tcGen` argument (recon `SHADER-RENDER-STATE.md` §1: `reflection` is the only
/// spelling that appears anywhere in the shipped corpus, per `SHADER-CORPUS-CENSUS.md` §5).
/// [`TcGen::Reflection`] is extracted like any other stage field; M2.5 Chunk 2 renders it as a
/// view-space reflection UV (recon `MULTIPASS-AND-SKY.md` Q2) -- see `gpu.rs`'s `ShaderKind::Reflection`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TcGen {
    #[default]
    None,
    Reflection,
}

/// `rgbGen`/`alphaGen wave <func> <base> <amp> <phase> <freq>`'s trailing four numeric parameters,
/// bundled with the shape (recon `ANIMATION-AND-COLOR.md` Q1). Evaluated by
/// [`crate::level::wave::evaluate`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaveSpec {
    pub func: WaveFunc,
    pub params: WaveParams,
}

/// `rgbGen`'s argument (recon Q1/Q2): the shipped corpus only ever uses `wave`/`vertex`
/// (`SHADER-CORPUS-CENSUS.md` §8); `identity`/`entity`/`lightingDiffuse` have grammar tokens but
/// zero shipped occurrences and are not modeled -- an unrecognized argument (or none at all)
/// resolves to [`Self::None`], the same "texture's own color, unmultiplied" behavior as every
/// pre-M2.6 stage already had.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum RgbGen {
    /// No directive, or an unrecognized argument: `COLOROP=SELECTARG1` in the original (recon
    /// Q1's `sub_4B4CF0`) -- the texture's own sampled color, unmultiplied.
    #[default]
    None,
    /// Mode 2: a uniform per-draw grayscale tint recomputed from the game clock every frame
    /// (recon Q1). NOT a per-vertex color.
    Wave(WaveSpec),
    /// Mode 4: the vertex's own stored color (recon Q2). See `ANIMATION-AND-COLOR.md`'s Q2 for
    /// why this milestone does NOT wire a `general/basis` channel to it (measured, not assumed --
    /// `oracle/KNOWN_DIVERGENCES.md`); this renders identically to [`Self::None`] until/unless a
    /// vertex color channel is added.
    Vertex,
}

/// `alphaGen`'s argument. Structurally identical to [`RgbGen`] (recon Q1/Q2: both directives
/// share one code path and one blob-field shape) but kept as its own type because a stage can
/// combine any `rgbGen` with any `alphaGen` independently, and the shipped corpus's `alphaGen` is
/// *always* `vertex` -- never `wave` (`SHADER-CORPUS-CENSUS.md` §8).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum AlphaGen {
    /// No directive, or an unrecognized argument: `ALPHAOP=SELECTARG1` -- the texture's own sampled
    /// alpha, unmultiplied.
    #[default]
    None,
    /// A uniform per-draw alpha tint from the same wave evaluator as [`RgbGen::Wave`]. Zero
    /// shipped occurrences (parsed for completeness/future data, per the plan's "parse them,
    /// evaluate them, count them as unmodeled if they appear").
    Wave(WaveSpec),
    /// The vertex's own stored alpha (recon Q2). See [`RgbGen::Vertex`]'s doc comment.
    Vertex,
}

/// One dynamic `tcMod` entry this milestone models (recon Q3). `tcMod scale` has NO dynamic case
/// in the original at all -- it is baked into [`RenderStage::uv_scale`]/[`BaseMaterial::uv_scale`]
/// at load time, unchanged since M2.1, and is deliberately NOT represented here.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TcModEntry {
    /// `tcMod rotate <speed>`: degrees per second, integrated by the elapsed game-clock time and
    /// converted to radians at evaluation time (`angle = speed * time * pi/180`), rotated around
    /// the UV center `(0.5, 0.5)` (recon Q3).
    Rotate { degrees_per_second: f32 },
    /// `tcMod scroll <u> <v>`: UV units per second (`offset = speed * time`, recon Q3).
    Scroll { speed_uv: [f32; 2] },
}

/// One ordered, renderable texture stage within a [`ShaderDef`] (design doc §1), everything the
/// M2.5 multipass renderer draws it with. Carries state a single-stage material never needed:
/// every stage's own `blendfunc`/alpha-test/depth fields (not just the one
/// [`ShaderDef::base_material`] selects), whether it addresses `clampmap` (clamp) or `map`
/// (repeat), and its `tcGen` argument.
#[derive(Clone, Debug, PartialEq)]
pub struct RenderStage {
    pub texture: StageTexture,
    pub blend: BlendMode,
    pub uv_scale: [f32; 2],
    pub alpha_test: Option<f32>,
    /// This stage's own `depthwrite` resolution (design doc §5's per-stage rule); the multipass
    /// renderer additionally forces this off for every stage after the first, regardless of what
    /// is recorded here (design doc §2 -- that rule needs the stage's position in the list, which
    /// this type does not carry).
    pub depth_write: bool,
    pub depth_equal: bool,
    /// `clampmap` (clamp-to-edge) rather than `map` (repeat); design doc §4. Never `true` together
    /// with [`TcGen::Reflection`] in the shipped corpus (`SHADER-CORPUS-CENSUS.md` §4).
    pub clamp: bool,
    pub tcgen: TcGen,
    /// `nomipmap` (M2.7 item 2): see [`BaseMaterial::no_mipmap`].
    pub no_mipmap: bool,
    /// `nopicmip` (M2.7 item 2): see [`BaseMaterial::no_picmip`] -- parsed, deliberately inert.
    pub no_picmip: bool,
    /// `rgbGen` (recon Q1/Q2).
    pub rgb_gen: RgbGen,
    /// `alphaGen` (recon Q1/Q2).
    pub alpha_gen: AlphaGen,
    /// Dynamic `tcMod rotate`/`scroll` entries, in source order (recon Q3). Composed onto an
    /// identity accumulator via left-multiply in this same order -- i.e. reproducing the engine's
    /// own per-entry "compose onto the accumulator" chain (`sub_4B3C80`) -- by
    /// [`crate::level::gpu`]'s per-frame evaluation. Empty when the stage has no dynamic `tcMod`
    /// at all (the overwhelmingly common case: only 29 of 3603 shipped stages combine `rotate` and
    /// `scroll`, and the shipped combos are NOT always `rotate`-then-`scroll` in source order --
    /// verified against the real corpus, see the M2.6 report).
    pub tcmod: Vec<TcModEntry>,
    /// `zbias`'s literal integer argument, copied verbatim with no remap (recon Q4): every one of
    /// the 38 shipped occurrences is `-1`. `None` when the stage has no `zbias` directive.
    pub zbias: Option<i32>,
}

impl RenderStage {
    /// Whether this stage carries ANY directive [`MaterialState`]'s legacy single-stage model
    /// cannot represent at all: a `rgbGen`/`alphaGen` other than the pre-M2.6 implicit
    /// "texture's own color" default, a dynamic `tcMod`, or a `zbias`. `scene.rs`'s material-plan
    /// split routes a stage carrying any of these through the general multipass path even when it
    /// is the material's only stage, since the legacy fast path has nowhere to put this state --
    /// the same reasoning M2.5 Chunk 2 already applied to `tcGen reflection`.
    #[must_use]
    pub fn has_dynamic_state(&self) -> bool {
        !matches!(self.rgb_gen, RgbGen::None)
            || !matches!(self.alpha_gen, AlphaGen::None)
            || !self.tcmod.is_empty()
            || self.zbias.is_some()
    }
}

/// A material's full ordered list of renderable stages (design doc §1). Stages with no texture
/// directive at all (`map`/`clampmap`/`animmap`) are omitted -- there is nothing for the renderer
/// to draw for them, the same rule [`ShaderDef::base_material`] already applies to its single
/// selected stage.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StageList {
    pub stages: Vec<RenderStage>,
}

impl StageList {
    /// Whether this material is M2.1's folded fast path (design doc §3): the sequence is EXACTLY
    /// an opaque, repeat-addressed `map` stage followed by a `$lightmap` stage blended
    /// `dst_color src_color` -- the D3D7 two-stage `MODULATE2X` multitexture fold `sub_4B4980`
    /// performs natively (recon `MULTIPASS-AND-SKY.md` Q1). M2.1's existing single-draw
    /// `lightmap.wgsl` pipeline already IS that fold; a material matching this predicate keeps
    /// rendering through it unchanged instead of two separate per-stage draws. Requiring
    /// `!clamp` on the base stage is a deliberate restriction: the folded pipeline has no
    /// per-stage sampler selection (design doc §4), so a `clampmap` base stage falls through to
    /// the general multipass path instead, where clamp addressing is honored.
    ///
    /// Chunk 1 dropped any `tcGen reflection` stage before this check, which let the
    /// census's 382-definition reflection-then-lightmap pattern (and its smaller siblings, e.g.
    /// the `DST_COLOR ONE`-reflection variant) collapse to this same two-stage shape and take the
    /// fold -- silently skipping the reflection layer instead of drawing it. Chunk 2 renders that
    /// layer for real (`gpu.rs`'s `ShaderKind::Reflection`), so a genuine 3-stage
    /// base+reflection+lightmap material must NOT fold anymore: folding it would still skip the
    /// reflection draw. Operating on the raw, unfiltered stage list is the fix -- a material
    /// carrying a reflection stage anywhere no longer has exactly two stages, so it falls through
    /// to the general per-stage path below, where every stage (including the reflection one)
    /// actually draws. See `oracle/KNOWN_DIVERGENCES.md`'s M2.5 Chunk 1 entry, corrected here.
    ///
    /// Extends the same reasoning to any stage carrying dynamic state
    /// ([`RenderStage::has_dynamic_state`]): the folded fast path's single [`super::gpu::PreparedStage`]
    /// has nowhere to put a wave/tcMod/zbias evaluation, so a base+lightmap pair where either
    /// stage carries one falls through to the general path too, where it draws (and animates) for
    /// real instead of being silently approximated by the fold.
    ///
    /// Also excludes either stage carrying [`TcGen::Reflection`] (review finding): the folded
    /// pipeline is a fixed two-texture `MODULATE2X` and has no reflection UV derivation to fall
    /// back on either, the same structural reason `clamp` is excluded above. This used to be true
    /// only as a fact about the shipped corpus ("a material carrying a reflection stage no longer
    /// has exactly two stages", since a real base+reflection+lightmap material is three stages) --
    /// not a fact this predicate itself enforced. Making it explicit means a hypothetical two-stage
    /// `[map + tcGen reflection] -> [$lightmap dst_color src_color]` material (zero shipped
    /// occurrences, but nothing before this stopped it from folding) can no longer fold into a
    /// pipeline that would silently drop its reflection layer.
    #[must_use]
    pub fn folds_to_lightmap_pair(&self) -> bool {
        let [first, second] = self.stages.as_slice() else {
            return false;
        };
        matches!(first.texture, StageTexture::Map(_))
            && matches!(first.blend, BlendMode::Opaque)
            && !first.clamp
            && first.tcgen == TcGen::None
            && !first.has_dynamic_state()
            && matches!(second.texture, StageTexture::Lightmap)
            && matches!(
                second.blend,
                BlendMode::Blend {
                    source: BlendFactor::DstColor,
                    destination: BlendFactor::SrcColor,
                }
            )
            && second.tcgen == TcGen::None
            && !second.has_dynamic_state()
    }
}

/// One D3D7-native alpha-blend factor, named after the shipped `.shader` keyword spellings
/// rather than any particular graphics API's enum. Recon: `SHADER-RENDER-STATE.md` §2 — the
/// engine uses stock, unremapped `D3DBLEND` numbering, and this dialect's grammar has no
/// `dst_alpha`/`inv_dst_alpha` tokens at all (`T_DST_ALPHA` is absent from the token table), so
/// those two are deliberately not modeled here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BlendFactor {
    One,
    Zero,
    SrcColor,
    InvSrcColor,
    SrcAlpha,
    InvSrcAlpha,
    DstColor,
    InvDstColor,
}

/// The selected stage's blend state, faithfully carrying the observed two-factor pair through
/// (design doc §2) except for one deliberate M2.2 exception.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BlendMode {
    /// No `blendfunc` directive, or the literal `one zero` pair: replace the framebuffer.
    #[default]
    Opaque,
    /// A `dst_color` (modulate-family) source factor selected because the material has no `one
    /// zero` stage to draw instead — i.e. a multipass material whose earlier stages this
    /// milestone does not draw. Blending it against the bare background would be wrong, so it is
    /// rendered **opaque** instead (same as [`Self::Opaque`]) and this variant exists so the
    /// corpus histogram can count how often that approximation applies. True multipass drawing is
    /// deferred to M2.5 (design doc §2, "deliberate exception").
    ModulateOpaqueFallback {
        source: BlendFactor,
        destination: BlendFactor,
    },
    /// Any other explicit two-factor blend, carried through unmodified.
    Blend {
        source: BlendFactor,
        destination: BlendFactor,
    },
}

/// Material-level face culling, D3D7's own default (`D3DCULL_NONE`) unless a shader says
/// otherwise (recon `SHADER-RENDER-STATE.md` §3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CullMode {
    #[default]
    None,
    Back,
    Front,
}

/// Per-material render state the renderer needs beyond the base texture: extracted from the same
/// selected stage [`ShaderDef::base_material`] picks, plus the material-level `cull`/
/// `surfaceparam` directives (design doc §1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaterialState {
    /// From the selected stage's `blendfunc`.
    pub blend: BlendMode,
    /// Material level; default [`CullMode::None`].
    pub cull: CullMode,
    /// Alpha-test discard threshold in `[0, 1]`: keep the fragment when `alpha > alpha_test`.
    /// `gt0` -> `Some(0.0)`; `ge128` -> `Some(127.5 / 255.0)` (`>= 128` over 8-bit values is
    /// exactly `> 127.5`); no `alphaFunc`, or an unmodeled spelling -> `None` (design doc §3).
    pub alpha_test: Option<f32>,
    /// Whether the selected stage writes depth. Default **on** for an opaque (`one zero` /
    /// absent / modulate-fallback) selected stage, **off** for any other blend; an explicit
    /// `depthwrite` directive forces it on regardless (design doc §5 — the engine's true
    /// unspecified default was not recovered, so this is a documented assumption, not a fact).
    pub depth_write: bool,
    /// `depthfunc equal` on the selected stage.
    pub depth_equal: bool,
    /// `!surfaceparam nolightmap`, material level.
    pub lightmapped: bool,
    /// `surfaceparam trans`, material level. Recorded for sort-bucket use; recon could not
    /// establish whether the original treats it as a render or a collision flag (§6).
    pub trans: bool,
    /// `surfaceparam nonsolid`, material level. A trace flag, not a render flag (design doc §7) —
    /// recorded here only because it is read from the same material-level directives.
    pub nonsolid: bool,
    /// `nomipmap` on the selected base stage (M2.7 item 2): upload a single mip level for this
    /// texture instead of a full chain. See [`BaseMaterial::no_mipmap`] -- this mirrors it for the
    /// legacy single-stage/folded path, which resolves a texture from `MaterialState` rather than
    /// a [`RenderStage`].
    pub no_mipmap: bool,
    /// `nopicmip` on the selected base stage (M2.7 item 2): parsed, deliberately inert. See
    /// [`BaseMaterial::no_picmip`].
    pub no_picmip: bool,
    /// `clampmap` (clamp-to-edge) rather than `map` (repeat) on the selected base stage. Mirrors
    /// [`RenderStage::clamp`] for the legacy single-stage/folded path (review finding: this field
    /// did not exist before, so `gpu.rs`'s `prepare_draw` had nowhere to put it and hard-coded
    /// repeat addressing for every material routed through the legacy path -- including every
    /// single-stage `clampmap` material, e.g. all 48 shipped skybox faces, none of which fold to
    /// the two-stage lightmap pair and so never reached [`StageList::folds_to_lightmap_pair`]'s
    /// own `clampmap` exclusion at all).
    pub clamp: bool,
    /// Which of the fields above fell back to a conservative default because the source directive
    /// was present but this milestone could not classify its argument(s) — as opposed to falling
    /// back because the directive was simply absent, or because it was the genuine engine default
    /// spelling (e.g. explicit `blendfunc one zero`, explicit `cull none`). Lets a reader of the
    /// corpus histogram tell "genuinely opaque/untested/two-sided" from "we did not understand
    /// this shipped directive" (review finding: several of these collapsed into the same bucket as
    /// the true default, silently).
    pub unmodeled: UnmodeledDirectives,
}

/// Tracks, per [`MaterialState`] field, whether a directive was present but syntactically
/// unrecognized (unknown argument, wrong argument count, …) and therefore replaced by that
/// field's conservative default rather than a value this milestone actually understood. All
/// `false` for a definition/stage that used only recognized spellings, or omitted the directive
/// entirely.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UnmodeledDirectives {
    /// `blendfunc` present with an unrecognized factor pair, an unmodeled shorthand
    /// (`filter`/`modulate2x`), or any argument count other than 1 or 2.
    pub blend: bool,
    /// `cull` present with an argument other than `back`/`front`/`none`, or with none at all.
    pub cull: bool,
    /// `alphaFunc` present with an argument other than `gt0`/`ge128` (e.g. `lt128`).
    pub alpha_test: bool,
    /// `depthfunc` present with an argument other than `equal` (e.g. `always`).
    pub depth_compare: bool,
}

impl Default for MaterialState {
    /// The state for a piece whose material could not be resolved at all (no matching shader
    /// definition for its name). Deliberately identical to what a definition with no directives
    /// at all would produce (see `absent_directives_produce_the_conservative_default_state` in
    /// `tests/shader_parser.rs`) rather than a blanket per-field `Default` derive, since a plain
    /// `bool::default()` would get `depth_write`/`lightmapped` backwards.
    fn default() -> Self {
        Self {
            blend: BlendMode::default(),
            cull: CullMode::default(),
            alpha_test: None,
            depth_write: true,
            depth_equal: false,
            lightmapped: true,
            trans: false,
            nonsolid: false,
            no_mipmap: false,
            no_picmip: false,
            clamp: false,
            unmodeled: UnmodeledDirectives::default(),
        }
    }
}

/// A source-location-aware shader parse error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShaderError {
    pub line: usize,
    pub column: usize,
    pub message: String,
}

/// A nonfatal source-location diagnostic emitted while recovering a known
/// malformed brace pattern in shipped shader data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShaderDiagnostic {
    pub line: usize,
    pub column: usize,
    pub message: String,
}

impl fmt::Display for ShaderError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}:{}: {}", self.line, self.column, self.message)
    }
}
