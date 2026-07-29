//! Parser and conservative base-texture selection for Quake-style shader files.
//!
//! The parser intentionally preserves directives it does not yet interpret.  This
//! lets later renderer milestones add semantics without re-tokenizing game data.

use super::wave::{WaveFunc, WaveParams};
use std::collections::BTreeMap;
use std::fmt;

const MAX_TOKENS: usize = 262_144;
const MAX_TOKEN_BYTES: usize = 16_384;
const MAX_SOURCE_BYTES: usize = 64 * 1024 * 1024;
const MAX_DEFINITIONS: usize = 32_768;
const MAX_STAGES_PER_DEFINITION: usize = 4_096;
const MAX_DIRECTIVES_PER_BLOCK: usize = 65_536;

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
    /// `rgbGen` (M2.6, recon Q1/Q2).
    pub rgb_gen: RgbGen,
    /// `alphaGen` (M2.6, recon Q1/Q2).
    pub alpha_gen: AlphaGen,
    /// Dynamic `tcMod rotate`/`scroll` entries, in source order (M2.6, recon Q3). Composed onto an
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
    /// cannot represent at all (M2.6): a `rgbGen`/`alphaGen` other than the pre-M2.6 implicit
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
    /// M2.5 Chunk 1 dropped any `tcGen reflection` stage before this check, which let the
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
    /// M2.6 extends the same reasoning to any stage carrying dynamic state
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

impl std::error::Error for ShaderError {}

impl ShaderFile {
    pub fn parse(source: &str) -> Result<Self, ShaderError> {
        Self::parse_bytes(source.as_bytes())
    }

    /// Parses raw shader-file bytes. `//` and `/* ... */` comments are skipped
    /// before decoding, allowing the original CP1251 comments to be read safely.
    /// Non-comment tokens use deterministic UTF-8 lossy decoding (`U+FFFD` for
    /// invalid byte sequences); shipped directives and asset paths are ASCII.
    pub fn parse_bytes(source: &[u8]) -> Result<Self, ShaderError> {
        Parser::new(tokenize(source)?).parse_file()
    }

    /// Returns the first matching definition in source order. Duplicates are not
    /// discarded; inspect all of them with [`Self::definitions_named`].
    pub fn definition(&self, name: &str) -> Option<&ShaderDef> {
        self.definitions
            .iter()
            .find(|definition| definition.name.eq_ignore_ascii_case(name))
    }

    /// Returns every definition with this ASCII-case-insensitive name, in source
    /// order. This makes duplicate definitions explicit rather than overwriting
    /// one during parsing.
    pub fn definitions_named<'a>(
        &'a self,
        name: &'a str,
    ) -> impl Iterator<Item = &'a ShaderDef> + 'a {
        self.definitions
            .iter()
            .filter(move |definition| definition.name.eq_ignore_ascii_case(name))
    }

    /// Produces a normalized lookup of the first source-order definition for each
    /// name. The original [`Self::definitions`] vector still retains duplicates.
    pub fn first_definitions_by_normalized_name(&self) -> BTreeMap<String, &ShaderDef> {
        let mut result = BTreeMap::new();
        for definition in &self.definitions {
            result
                .entry(definition.name.to_ascii_lowercase())
                .or_insert(definition);
        }
        result
    }
}

impl ShaderDef {
    /// Chooses a usable base texture without attempting to emulate every legacy
    /// shader directive. Ties deliberately retain first-in-file ordering.
    pub fn base_material(&self) -> Option<BaseMaterial> {
        self.selected_base_stage().map(|(_, material)| material)
    }

    /// Every renderable stage, in source order (design doc §1). The M2.5 multipass renderer draws
    /// one draw per entry, over the same geometry, instead of the single stage
    /// [`Self::base_material`]/[`Self::material_state`] select. A definition with no renderable
    /// stage at all (no `map`/`clampmap`/`animmap` in any stage block) produces an empty list; the
    /// caller falls back to [`Self::base_material`]'s conservative single-stage/no-stage handling.
    #[must_use]
    pub fn stage_list(&self) -> StageList {
        StageList {
            stages: self
                .stages
                .iter()
                .filter_map(ShaderStage::render_stage)
                .collect(),
        }
    }

    /// The full per-draw render state: material-level `cull`/`surfaceparam` directives, plus the
    /// blend/alpha-test/depth fields of the same stage [`Self::base_material`] selects. A
    /// definition with no usable base stage at all (e.g. lightmap-only or reflection-only, see
    /// [`ShaderStage::base_material`]) still gets a well-defined, conservative state: opaque, no
    /// alpha test, depth-write on.
    #[must_use]
    pub fn material_state(&self) -> MaterialState {
        let stage_state = self.selected_base_stage().map(|(stage, _)| stage.state());
        let (blend, alpha_test, depth_write, depth_equal, clamp, stage_unmodeled) = stage_state
            .map_or(
                (
                    BlendMode::Opaque,
                    None,
                    true,
                    false,
                    false,
                    UnmodeledDirectives::default(),
                ),
                |state| {
                    (
                        state.blend,
                        state.alpha_test,
                        state.depth_write,
                        state.depth_equal,
                        state.clamp,
                        UnmodeledDirectives {
                            blend: state.blend_unmodeled,
                            cull: false,
                            alpha_test: state.alpha_test_unmodeled,
                            depth_compare: state.depth_compare_unmodeled,
                        },
                    )
                },
            );
        let (cull, cull_unmodeled) = self.cull();
        // M2.7 item 2: read directly off the selected stage rather than threading through
        // `StageState` -- `no_mipmap`/`no_picmip` don't interact with blend/alpha/depth
        // resolution, so there is nothing else for a dedicated tuple slot to carry.
        let (no_mipmap, no_picmip) =
            self.selected_base_stage()
                .map_or((false, false), |(stage, _)| {
                    (
                        stage.has_bare_directive("nomipmap"),
                        stage.has_bare_directive("nopicmip"),
                    )
                });
        MaterialState {
            blend,
            cull,
            alpha_test,
            depth_write,
            depth_equal,
            lightmapped: !self.has_surfaceparam("nolightmap"),
            trans: self.has_surfaceparam("trans"),
            nonsolid: self.has_surfaceparam("nonsolid"),
            no_mipmap,
            no_picmip,
            clamp,
            unmodeled: UnmodeledDirectives {
                cull: cull_unmodeled,
                ..stage_unmodeled
            },
        }
    }

    /// The stage `base_material`/`material_state` agree on, ranked by [`ShaderStage::base_score`].
    /// Ties deliberately retain first-in-file ordering.
    fn selected_base_stage(&self) -> Option<(&ShaderStage, BaseMaterial)> {
        let mut best: Option<(u8, &ShaderStage, BaseMaterial)> = None;
        for stage in &self.stages {
            let (Some(material), Some(score)) = (stage.base_material(), stage.base_score()) else {
                continue;
            };
            if best
                .as_ref()
                .is_none_or(|(best_score, _, _)| score > *best_score)
            {
                best = Some((score, stage, material));
            }
        }
        best.map(|(_, stage, material)| (stage, material))
    }

    /// Material-level `cull`; the shipped corpus has only `back`/`none` arguments, `front` is
    /// modeled for completeness (recon `SHADER-RENDER-STATE.md` §1's token table). An unrecognized
    /// argument (or a `cull` directive with none at all) still resolves to the device's own default
    /// [`CullMode::None`] (§3), same as an absent directive, but is reported via the returned `bool`
    /// so the corpus census can tell the two apart.
    fn cull(&self) -> (CullMode, bool) {
        self.directives
            .iter()
            .find(|directive| is_word(&directive.name, "cull"))
            .map_or((CullMode::None, false), |directive| {
                match directive.arguments.first() {
                    Some(argument) if is_word(argument, "back") => (CullMode::Back, false),
                    Some(argument) if is_word(argument, "front") => (CullMode::Front, false),
                    Some(argument) if is_word(argument, "none") => (CullMode::None, false),
                    _ => (CullMode::None, true),
                }
            })
    }

    /// Whether any material-level `surfaceparam` directive names `flag` among its arguments. The
    /// shipped corpus writes one flag per directive (`surfaceparam nolightmap`), but this also
    /// tolerates several on one line.
    fn has_surfaceparam(&self, flag: &str) -> bool {
        self.directives.iter().any(|directive| {
            is_word(&directive.name, "surfaceparam")
                && directive
                    .arguments
                    .iter()
                    .any(|argument| is_word(argument, flag))
        })
    }
}

impl ShaderStage {
    fn base_material(&self) -> Option<BaseMaterial> {
        if self.has_lightmap() || self.has_reflection_tcgen() {
            return None;
        }
        let texture = self.directives.iter().find_map(|directive| {
            (is_word(&directive.name, "map") || is_word(&directive.name, "clampmap"))
                .then(|| directive.arguments.first())
                .flatten()
                .filter(|texture| !is_word(texture, "$lightmap"))
        })?;

        let uv_scale = self.accumulated_uv_scale();
        // Parsing rejects scale directives whose accumulated value would be
        // non-finite, so this is a defensive assertion of that invariant.
        if !uv_scale.iter().all(|value| value.is_finite()) {
            return None;
        }
        Some(BaseMaterial {
            texture: texture.clone(),
            uv_scale,
            no_mipmap: self.has_bare_directive("nomipmap"),
            no_picmip: self.has_bare_directive("nopicmip"),
        })
    }

    /// Every renderable stage carries a texture (`map`/`clampmap`, or the `$lightmap` marker), a
    /// `blendfunc`/alpha-test/depth state independent of any other stage's, whether it addresses
    /// `clampmap` (clamp) rather than `map` (repeat), and its `tcGen` argument (design doc §1). A
    /// stage with neither `map` nor `clampmap` at all (e.g. an empty `{ }` block) has nothing to
    /// draw and is skipped, mirroring [`Self::base_material`]'s own requirement.
    fn render_stage(&self) -> Option<RenderStage> {
        let (texture_directive, clamp) = self.directives.iter().find_map(|directive| {
            if is_word(&directive.name, "map") {
                Some((directive, false))
            } else if is_word(&directive.name, "clampmap") {
                Some((directive, true))
            } else {
                None
            }
        })?;
        let argument = texture_directive.arguments.first()?;
        let texture = if is_word(argument, "$lightmap") {
            StageTexture::Lightmap
        } else {
            StageTexture::Map(argument.clone())
        };
        let uv_scale = self.accumulated_uv_scale();
        if !uv_scale.iter().all(|value| value.is_finite()) {
            return None;
        }
        // Deliberately NOT `Self::blend_mode`/`Self::state`: those apply the M2.2 single-selected-
        // stage `ModulateOpaqueFallback` approximation ("no earlier opaque stage was drawn, so
        // render this dst_color stage opaque instead"), which does not apply here -- the multipass
        // stage list draws every earlier stage for real, so a `dst_color` stage here is a genuine
        // blend against what stage 0 already wrote, not a stand-in for it.
        let blend = self.literal_blend_mode();
        let (alpha_test, _) = self.alpha_test();
        let (depth_equal, _) = self.depthfunc_equal();
        let explicit_depth_write = self
            .directives
            .iter()
            .any(|directive| is_word(&directive.name, "depthwrite"));
        // This stage's own depthwrite resolution (design doc §5); the renderer additionally forces
        // this off for every stage after the first (design doc §2), which needs this stage's
        // position in the list and so is applied by the caller, not here.
        let depth_write = explicit_depth_write || matches!(blend, BlendMode::Opaque);
        Some(RenderStage {
            texture,
            blend,
            uv_scale,
            alpha_test,
            depth_write,
            depth_equal,
            clamp,
            tcgen: if self.has_reflection_tcgen() {
                TcGen::Reflection
            } else {
                TcGen::None
            },
            no_mipmap: self.has_bare_directive("nomipmap"),
            no_picmip: self.has_bare_directive("nopicmip"),
            rgb_gen: self.rgb_gen(),
            alpha_gen: self.alpha_gen(),
            tcmod: self.dynamic_tcmod(),
            zbias: self.zbias(),
        })
    }

    /// `rgbGen`'s argument (M2.6, recon Q1/Q2). An unrecognized argument (e.g. the zero-occurrence
    /// `identity`/`entity`/`lightingDiffuse`, or a malformed `wave` missing one of its four numeric
    /// parameters) falls back to [`RgbGen::None`], same as an absent directive.
    fn rgb_gen(&self) -> RgbGen {
        gen_directive(
            &self.directives,
            "rgbgen",
            RgbGen::None,
            RgbGen::Wave,
            RgbGen::Vertex,
        )
    }

    /// `alphaGen`'s argument (M2.6, recon Q1/Q2). Structurally identical to [`Self::rgb_gen`]; see
    /// [`AlphaGen`]'s doc comment for why it is still its own type.
    fn alpha_gen(&self) -> AlphaGen {
        gen_directive(
            &self.directives,
            "alphagen",
            AlphaGen::None,
            AlphaGen::Wave,
            AlphaGen::Vertex,
        )
    }

    /// Every `tcMod rotate`/`scroll` directive in this stage, in source order (M2.6, recon Q3).
    /// `tcMod scale` is excluded (handled separately by [`Self::accumulated_uv_scale`]); a
    /// malformed entry (wrong argument count, non-finite value) is skipped rather than rejecting
    /// the whole stage, matching this parser's general "preserve what we can, on a directive we
    /// choose not to model faithfully" posture.
    fn dynamic_tcmod(&self) -> Vec<TcModEntry> {
        let mut entries = Vec::new();
        for directive in &self.directives {
            if !is_word(&directive.name, "tcmod") {
                continue;
            }
            match directive.arguments.as_slice() {
                [kind, speed] if is_word(kind, "rotate") => {
                    if let Ok(degrees_per_second) = speed.parse::<f32>() {
                        if degrees_per_second.is_finite() {
                            entries.push(TcModEntry::Rotate { degrees_per_second });
                        }
                    }
                }
                [kind, u, v] if is_word(kind, "scroll") => {
                    if let (Ok(u), Ok(v)) = (u.parse::<f32>(), v.parse::<f32>()) {
                        if u.is_finite() && v.is_finite() {
                            entries.push(TcModEntry::Scroll { speed_uv: [u, v] });
                        }
                    }
                }
                _ => {}
            }
        }
        entries
    }

    /// `zbias`'s literal integer argument, copied verbatim (M2.6, recon Q4). `None` when absent or
    /// unparsable.
    fn zbias(&self) -> Option<i32> {
        self.directives
            .iter()
            .find(|directive| is_word(&directive.name, "zbias"))
            .and_then(|directive| directive.arguments.first())
            .and_then(|argument| argument.parse::<i32>().ok())
    }

    /// The product of every `tcMod scale` directive in this stage, `[1.0, 1.0]` if none. Shared by
    /// [`Self::base_material`] and [`Self::render_stage`]; parsing already rejects a non-finite
    /// accumulated product (`Parser::validate_scale_product`), so callers only need to re-check it
    /// defensively.
    fn accumulated_uv_scale(&self) -> [f32; 2] {
        let mut uv_scale = [1.0_f32, 1.0_f32];
        for directive in &self.directives {
            let Some([x, y]) = scale_values(directive) else {
                continue;
            };
            uv_scale[0] *= x;
            uv_scale[1] *= y;
        }
        uv_scale
    }

    fn base_score(&self) -> Option<u8> {
        if self.has_lightmap() || self.has_reflection_tcgen() {
            return None;
        }
        self.directives.iter().find_map(|directive| {
            (is_word(&directive.name, "map") || is_word(&directive.name, "clampmap"))
                .then(|| directive.arguments.first())
                .flatten()
                .filter(|texture| !is_word(texture, "$lightmap"))
        })?;

        if self.has_blend("one", "zero") {
            Some(3)
        } else if self.has_blend("src_alpha", "inv_src_alpha") {
            Some(2)
        } else {
            Some(1)
        }
    }

    /// Whether this stage carries a zero-argument directive named `name` (`nomipmap`/`nopicmip`,
    /// M2.7 item 2 -- both shipped as bare keywords, no arguments, per
    /// `SHADER-CORPUS-CENSUS.md`'s §"per-stage directives" and the shipped `.shader` corpus
    /// itself). Tolerates a stray trailing argument on an otherwise-recognized keyword rather than
    /// rejecting the whole stage over it -- the shipped corpus never has one, but the parser
    /// preserves whatever arguments were written verbatim (this module's own doc comment), so a
    /// malformed/modded file with one should still count.
    fn has_bare_directive(&self, name: &str) -> bool {
        self.directives
            .iter()
            .any(|directive| is_word(&directive.name, name))
    }

    fn has_lightmap(&self) -> bool {
        self.directives.iter().any(|directive| {
            (is_word(&directive.name, "map") || is_word(&directive.name, "clampmap"))
                && directive
                    .arguments
                    .first()
                    .is_some_and(|texture| is_word(texture, "$lightmap"))
        })
    }

    fn has_reflection_tcgen(&self) -> bool {
        self.directives.iter().any(|directive| {
            is_word(&directive.name, "tcgen")
                && directive
                    .arguments
                    .first()
                    .is_some_and(|argument| is_word(argument, "reflection"))
        })
    }

    fn has_blend(&self, source: &str, destination: &str) -> bool {
        self.directives.iter().any(|directive| {
            is_word(&directive.name, "blendfunc")
                && directive.arguments.len() >= 2
                && is_word(&directive.arguments[0], source)
                && is_word(&directive.arguments[1], destination)
        })
    }

    /// Everything [`ShaderDef::material_state`] reads from the selected base stage's own
    /// directives (design doc §1/§2/§3/§5), plus which of them fell back to a default because the
    /// directive was present but unrecognized rather than absent.
    fn state(&self) -> StageState {
        let (blend, blend_unmodeled) = self.blend_mode();
        let (alpha_test, alpha_test_unmodeled) = self.alpha_test();
        let (depth_equal, depth_compare_unmodeled) = self.depthfunc_equal();
        let explicit_depth_write = self
            .directives
            .iter()
            .any(|directive| is_word(&directive.name, "depthwrite"));
        // Design doc §5: default on for an opaque selected stage (including the modulate-family
        // opaque fallback, since that is what actually gets drawn this milestone), off otherwise;
        // an explicit `depthwrite` always forces it on.
        let depth_write = explicit_depth_write
            || matches!(
                blend,
                BlendMode::Opaque | BlendMode::ModulateOpaqueFallback { .. }
            );
        StageState {
            blend,
            blend_unmodeled,
            alpha_test,
            alpha_test_unmodeled,
            depth_write,
            depth_equal,
            depth_compare_unmodeled,
            clamp: self.is_clampmap(),
        }
    }

    /// Whether this stage's own texture directive is `clampmap` (clamp-to-edge) rather than `map`
    /// (repeat) -- the same per-stage detection [`Self::render_stage`] uses, extracted here so
    /// [`Self::state`] can carry it into [`MaterialState::clamp`] for the legacy single-stage path
    /// (review finding: that path previously had no field to carry this at all).
    fn is_clampmap(&self) -> bool {
        self.directives
            .iter()
            .find_map(|directive| {
                if is_word(&directive.name, "map") {
                    Some(false)
                } else if is_word(&directive.name, "clampmap") {
                    Some(true)
                } else {
                    None
                }
            })
            .unwrap_or(false)
    }

    /// `depthfunc equal` -> `true` (design doc §5), plus whether a `depthfunc` directive was
    /// present with an argument other than `equal` (e.g. the shipped `TipLayer`'s `always`).
    fn depthfunc_equal(&self) -> (bool, bool) {
        self.directives
            .iter()
            .find(|directive| is_word(&directive.name, "depthfunc"))
            .map_or((false, false), |directive| {
                match directive.arguments.first() {
                    Some(argument) if is_word(argument, "equal") => (true, false),
                    _ => (false, true),
                }
            })
    }

    /// Literal `blendfunc` factor classification for one stage in a [`StageList`] (design doc §2):
    /// `one zero` (or an absent/unrecognized `blendfunc`) is opaque, everything else is a faithful
    /// two-factor [`BlendMode::Blend`] -- unlike [`Self::blend_mode`]/[`classify_blend`], a
    /// `dst_color` source is never downgraded to [`BlendMode::ModulateOpaqueFallback`] here (see
    /// [`Self::render_stage`]'s doc comment for why that approximation does not apply per-stage).
    fn literal_blend_mode(&self) -> BlendMode {
        let Some(directive) = self
            .directives
            .iter()
            .find(|directive| is_word(&directive.name, "blendfunc"))
        else {
            return BlendMode::Opaque;
        };
        let factors = match directive.arguments.as_slice() {
            [shorthand] if is_word(shorthand, "blend") => {
                Some((BlendFactor::SrcAlpha, BlendFactor::InvSrcAlpha))
            }
            [shorthand] if is_word(shorthand, "add") => Some((BlendFactor::One, BlendFactor::One)),
            [source, destination] => {
                match (parse_blend_factor(source), parse_blend_factor(destination)) {
                    (Some(source), Some(destination)) => Some((source, destination)),
                    _ => None,
                }
            }
            _ => None,
        };
        match factors {
            Some((BlendFactor::One, BlendFactor::Zero)) | None => BlendMode::Opaque,
            Some((source, destination)) => BlendMode::Blend {
                source,
                destination,
            },
        }
    }

    /// Faithful `blendfunc` factor mapping plus the two observed shorthands (design doc §2), plus
    /// whether a `blendfunc` directive was present but not classified. `filter`/`modulate2x` are
    /// grammar-level shorthands (recon `SHADER-RENDER-STATE.md` §1) with zero occurrences in the
    /// shipped corpus; not modeled, falls through to [`BlendMode::Opaque`] like any other
    /// unrecognized spelling or argument count rather than guessing their expansion — but unlike a
    /// genuinely absent directive or a literal `one zero`, this is reported as unmodeled.
    fn blend_mode(&self) -> (BlendMode, bool) {
        let Some(directive) = self
            .directives
            .iter()
            .find(|directive| is_word(&directive.name, "blendfunc"))
        else {
            return (BlendMode::Opaque, false);
        };
        match directive.arguments.as_slice() {
            [shorthand] if is_word(shorthand, "blend") => (
                BlendMode::Blend {
                    source: BlendFactor::SrcAlpha,
                    destination: BlendFactor::InvSrcAlpha,
                },
                false,
            ),
            [shorthand] if is_word(shorthand, "add") => (
                BlendMode::Blend {
                    source: BlendFactor::One,
                    destination: BlendFactor::One,
                },
                false,
            ),
            [source, destination] => {
                match (parse_blend_factor(source), parse_blend_factor(destination)) {
                    (Some(source), Some(destination)) => {
                        (classify_blend(source, destination), false)
                    }
                    _ => (BlendMode::Opaque, true),
                }
            }
            _ => (BlendMode::Opaque, true),
        }
    }

    /// `alphaFunc` -> discard threshold (design doc §3), plus whether an `alphaFunc` directive was
    /// present but not one of the two spellings observed in the shipped corpus; see
    /// [`MaterialState::alpha_test`].
    fn alpha_test(&self) -> (Option<f32>, bool) {
        let Some(directive) = self
            .directives
            .iter()
            .find(|directive| is_word(&directive.name, "alphafunc"))
        else {
            return (None, false);
        };
        match directive.arguments.first() {
            Some(argument) if is_word(argument, "gt0") => (Some(0.0), false),
            Some(argument) if is_word(argument, "ge128") => (Some(127.5 / 255.0), false),
            // `lt128` (grammar-level, recon §1) is never used in the shipped corpus, and its
            // "keep if LESS than" sense does not fit the single-threshold "discard when alpha <=
            // alpha_test" model this milestone uses; not modeled rather than guessed, but flagged.
            _ => (None, true),
        }
    }
}

/// Everything [`ShaderStage::state`] reads off a stage, plus one unmodeled flag per field that can
/// silently default (see [`UnmodeledDirectives`]).
struct StageState {
    blend: BlendMode,
    blend_unmodeled: bool,
    alpha_test: Option<f32>,
    alpha_test_unmodeled: bool,
    depth_write: bool,
    depth_equal: bool,
    depth_compare_unmodeled: bool,
    clamp: bool,
}

/// Shared `rgbGen`/`alphaGen` argument parser (M2.6, recon Q1/Q2): both directives resolve to the
/// same three shapes (`none`/`wave <func> <base> <amp> <phase> <freq>`/`vertex`), differing only
/// in which concrete enum they produce. `wave`'s five arguments (the function name plus four
/// numeric parameters) must all parse and be finite, or the whole directive falls back to `none`.
fn gen_directive<T: Copy>(
    directives: &[Directive],
    name: &str,
    none: T,
    wave: fn(WaveSpec) -> T,
    vertex: T,
) -> T {
    let Some(directive) = directives
        .iter()
        .find(|directive| is_word(&directive.name, name))
    else {
        return none;
    };
    match directive.arguments.as_slice() {
        [kind] if is_word(kind, "vertex") => vertex,
        [kind, func, base, amp, phase, freq] if is_word(kind, "wave") => {
            let parsed = WaveFunc::parse(func).zip(
                base.parse::<f32>()
                    .ok()
                    .zip(amp.parse::<f32>().ok())
                    .zip(phase.parse::<f32>().ok().zip(freq.parse::<f32>().ok())),
            );
            match parsed {
                Some((func, ((base, amp), (phase, freq))))
                    if [base, amp, phase, freq].into_iter().all(f32::is_finite) =>
                {
                    wave(WaveSpec {
                        func,
                        params: WaveParams {
                            base,
                            amp,
                            phase,
                            freq,
                        },
                    })
                }
                _ => none,
            }
        }
        _ => none,
    }
}

fn parse_blend_factor(word: &str) -> Option<BlendFactor> {
    if is_word(word, "one") {
        Some(BlendFactor::One)
    } else if is_word(word, "zero") {
        Some(BlendFactor::Zero)
    } else if is_word(word, "src_color") {
        Some(BlendFactor::SrcColor)
    } else if is_word(word, "inv_src_color") {
        Some(BlendFactor::InvSrcColor)
    } else if is_word(word, "src_alpha") {
        Some(BlendFactor::SrcAlpha)
    } else if is_word(word, "inv_src_alpha") {
        Some(BlendFactor::InvSrcAlpha)
    } else if is_word(word, "dst_color") {
        Some(BlendFactor::DstColor)
    } else if is_word(word, "inv_dst_color") {
        Some(BlendFactor::InvDstColor)
    } else {
        None
    }
}

/// `one zero` (or a stage with no `blendfunc`, handled by the caller) is opaque; a `dst_color`
/// source with no earlier opaque stage selected is the modulate-family fallback exception (design
/// doc §2); everything else is a faithful two-factor blend.
fn classify_blend(source: BlendFactor, destination: BlendFactor) -> BlendMode {
    if matches!(source, BlendFactor::One) && matches!(destination, BlendFactor::Zero) {
        BlendMode::Opaque
    } else if matches!(source, BlendFactor::DstColor) {
        BlendMode::ModulateOpaqueFallback {
            source,
            destination,
        }
    } else {
        BlendMode::Blend {
            source,
            destination,
        }
    }
}

fn is_word(value: &str, expected: &str) -> bool {
    value.eq_ignore_ascii_case(expected)
}

fn scale_values(directive: &Directive) -> Option<[f32; 2]> {
    if !is_word(&directive.name, "tcmod")
        || directive.arguments.len() != 3
        || !is_word(&directive.arguments[0], "scale")
    {
        return None;
    }
    let x = directive.arguments[1].parse::<f32>().ok()?;
    let y = directive.arguments[2].parse::<f32>().ok()?;
    (x.is_finite() && y.is_finite()).then_some([x, y])
}

#[derive(Clone, Debug)]
struct Token {
    kind: TokenKind,
    line: usize,
    column: usize,
}

#[derive(Clone, Copy, Debug)]
struct SourcePos {
    line: usize,
    column: usize,
}

struct Tokenized {
    tokens: Vec<Token>,
    eof: SourcePos,
}

struct ParsedDirective {
    directive: Directive,
    scale_positions: Option<[SourcePos; 2]>,
}

#[derive(Clone, Debug)]
enum TokenKind {
    Word(String),
    OpenBrace,
    CloseBrace,
    Newline,
}

fn tokenize(source: &[u8]) -> Result<Tokenized, ShaderError> {
    if source.len() > MAX_SOURCE_BYTES {
        return Err(error(1, 1, "shader source exceeds size limit"));
    }
    let mut tokens = Vec::new();
    let mut index = 0;
    let mut line = 1;
    let mut column = 1;
    while index < source.len() {
        match source[index] {
            b' ' | b'\t' | 0x0B | 0x0C => {
                index += 1;
                column += 1;
            }
            b'\n' => {
                push_token(&mut tokens, TokenKind::Newline, line, column)?;
                index += 1;
                line += 1;
                column = 1;
            }
            b'\r' => {
                push_token(&mut tokens, TokenKind::Newline, line, column)?;
                index += 1;
                if source.get(index) == Some(&b'\n') {
                    index += 1;
                }
                line += 1;
                column = 1;
            }
            b'/' if source.get(index + 1) == Some(&b'/') => {
                index += 2;
                column += 2;
                while index < source.len() && !matches!(source[index], b'\r' | b'\n') {
                    index += 1;
                    column += 1;
                }
            }
            b'/' if source.get(index + 1) == Some(&b'*') => {
                let comment_line = line;
                let comment_column = column;
                index += 2;
                column += 2;
                loop {
                    if index == source.len() {
                        // Deliberately report the opening delimiter: it is the
                        // actionable location for a comment that never closes.
                        return Err(error(
                            comment_line,
                            comment_column,
                            "unterminated block comment",
                        ));
                    }
                    if source[index] == b'*' && source.get(index + 1) == Some(&b'/') {
                        index += 2;
                        column += 2;
                        break;
                    }
                    if source[index] == b'\r' {
                        index += 1;
                        if source.get(index) == Some(&b'\n') {
                            index += 1;
                        }
                        line += 1;
                        column = 1;
                    } else if source[index] == b'\n' {
                        index += 1;
                        line += 1;
                        column = 1;
                    } else {
                        index += 1;
                        column += 1;
                    }
                }
            }
            b'{' => {
                push_token(&mut tokens, TokenKind::OpenBrace, line, column)?;
                index += 1;
                column += 1;
            }
            b'}' => {
                push_token(&mut tokens, TokenKind::CloseBrace, line, column)?;
                index += 1;
                column += 1;
            }
            b'"' => {
                let token_line = line;
                let token_column = column;
                index += 1;
                column += 1;
                let start = index;
                while index < source.len() && source[index] != b'"' {
                    if matches!(source[index], b'\r' | b'\n') {
                        return Err(error(token_line, token_column, "unterminated quote"));
                    }
                    index += 1;
                    column += 1;
                }
                if index == source.len() {
                    return Err(error(token_line, token_column, "unterminated quote"));
                }
                let value = String::from_utf8_lossy(&source[start..index]).into_owned();
                if value.len() > MAX_TOKEN_BYTES {
                    return Err(error(token_line, token_column, "token exceeds size limit"));
                }
                push_token(
                    &mut tokens,
                    TokenKind::Word(value),
                    token_line,
                    token_column,
                )?;
                index += 1;
                column += 1;
            }
            _ => {
                let token_line = line;
                let token_column = column;
                let start = index;
                while index < source.len()
                    && !matches!(
                        source[index],
                        b' ' | b'\t' | 0x0B | 0x0C | b'\r' | b'\n' | b'{' | b'}'
                    )
                    && !(source[index] == b'/'
                        && matches!(source.get(index + 1), Some(b'/') | Some(b'*')))
                {
                    index += 1;
                    column += 1;
                }
                let value = String::from_utf8_lossy(&source[start..index]).into_owned();
                if value.len() > MAX_TOKEN_BYTES {
                    return Err(error(token_line, token_column, "token exceeds size limit"));
                }
                push_token(
                    &mut tokens,
                    TokenKind::Word(value),
                    token_line,
                    token_column,
                )?;
            }
        }
    }
    Ok(Tokenized {
        tokens,
        eof: SourcePos { line, column },
    })
}

fn push_token(
    tokens: &mut Vec<Token>,
    kind: TokenKind,
    line: usize,
    column: usize,
) -> Result<(), ShaderError> {
    if tokens.len() == MAX_TOKENS {
        return Err(error(line, column, "token count exceeds limit"));
    }
    tokens.push(Token { kind, line, column });
    Ok(())
}

struct Parser {
    tokens: Vec<Token>,
    position: usize,
    eof_line: usize,
    eof_column: usize,
    diagnostics: Vec<ShaderDiagnostic>,
}

impl Parser {
    fn new(tokenized: Tokenized) -> Self {
        Self {
            tokens: tokenized.tokens,
            position: 0,
            eof_line: tokenized.eof.line,
            eof_column: tokenized.eof.column,
            diagnostics: Vec::new(),
        }
    }

    fn parse_file(&mut self) -> Result<ShaderFile, ShaderError> {
        let mut definitions = Vec::new();
        self.skip_newlines();
        while self.current().is_some() {
            if definitions.len() == MAX_DEFINITIONS {
                return Err(self.current_error("definition count exceeds limit"));
            }
            if matches!(
                self.current_kind(),
                Some(TokenKind::OpenBrace | TokenKind::CloseBrace)
            ) {
                return Err(self.current_error("unexpected brace at shader-file scope"));
            }
            definitions.push(self.parse_definition()?);
            self.skip_newlines();
        }
        Ok(ShaderFile {
            definitions,
            diagnostics: std::mem::take(&mut self.diagnostics),
        })
    }

    fn parse_definition(&mut self) -> Result<ShaderDef, ShaderError> {
        let name = self.take_word("expected shader definition name")?;
        self.skip_newlines();
        self.expect_open("expected '{' after shader definition name")?;
        let directives = self.parse_directives_and_stages()?;
        Ok(ShaderDef {
            name,
            directives: directives.0,
            stages: directives.1,
        })
    }

    fn parse_directives_and_stages(
        &mut self,
    ) -> Result<(Vec<Directive>, Vec<ShaderStage>), ShaderError> {
        let mut directives = Vec::new();
        let mut stages = Vec::new();
        loop {
            self.skip_newlines();
            match self.current_kind() {
                Some(TokenKind::CloseBrace) => {
                    self.position += 1;
                    return Ok((directives, stages));
                }
                Some(TokenKind::OpenBrace) => {
                    if stages.len() == MAX_STAGES_PER_DEFINITION {
                        return Err(self.current_error("stage count exceeds limit"));
                    }
                    self.position += 1;
                    stages.push(self.parse_stage()?);
                }
                Some(TokenKind::Word(_)) => {
                    if self.is_recoverable_definition_header(!stages.is_empty()) {
                        let (line, column) = self
                            .current()
                            .map(|token| (token.line, token.column))
                            .unwrap_or((self.eof_line, self.eof_column));
                        self.diagnostics.push(ShaderDiagnostic {
                            line,
                            column,
                            message: "implicit close before next material definition".into(),
                        });
                        return Ok((directives, stages));
                    }
                    if directives.len() == MAX_DIRECTIVES_PER_BLOCK {
                        return Err(self.current_error("directive count exceeds limit"));
                    }
                    directives.push(self.parse_directive(true)?.directive);
                }
                Some(TokenKind::Newline) => self.position += 1,
                None => return Err(error(self.eof_line, self.eof_column, "unclosed '{'")),
            }
        }
    }

    fn parse_stage(&mut self) -> Result<ShaderStage, ShaderError> {
        let mut directives = Vec::new();
        let mut scale_positions = Vec::new();
        loop {
            self.skip_newlines();
            match self.current_kind() {
                Some(TokenKind::CloseBrace) => {
                    self.position += 1;
                    self.validate_scale_product(&directives, &scale_positions)?;
                    return Ok(ShaderStage { directives });
                }
                Some(TokenKind::OpenBrace) => {
                    return Err(self.current_error("unexpected '{' inside shader stage"));
                }
                Some(TokenKind::Word(_)) => {
                    if directives.len() == MAX_DIRECTIVES_PER_BLOCK {
                        return Err(self.current_error("directive count exceeds limit"));
                    }
                    let parsed = self.parse_directive(false)?;
                    scale_positions.push(parsed.scale_positions);
                    directives.push(parsed.directive);
                }
                Some(TokenKind::Newline) => self.position += 1,
                None => return Err(error(self.eof_line, self.eof_column, "unclosed '{'")),
            }
        }
    }

    fn parse_directive(&mut self, allow_stage_open: bool) -> Result<ParsedDirective, ShaderError> {
        let name_token = self.take_word_token("expected directive")?;
        let mut argument_tokens = Vec::new();
        while let Some(token) = self.current() {
            match &token.kind {
                TokenKind::Word(_) => {
                    argument_tokens.push(self.take_word_token("expected directive argument")?);
                }
                TokenKind::Newline | TokenKind::CloseBrace => break,
                TokenKind::OpenBrace if !allow_stage_open => {
                    return Err(error(
                        token.line,
                        token.column,
                        "unexpected brace in directive",
                    ));
                }
                TokenKind::OpenBrace => break,
            }
        }
        let directive = Directive {
            name: word_from_token(&name_token),
            arguments: argument_tokens.iter().map(word_from_token).collect(),
        };
        let scale_positions = self.validate_scale(&directive, &name_token, &argument_tokens)?;
        Ok(ParsedDirective {
            directive,
            scale_positions,
        })
    }

    fn validate_scale(
        &self,
        directive: &Directive,
        name_token: &Token,
        arguments: &[Token],
    ) -> Result<Option<[SourcePos; 2]>, ShaderError> {
        if !is_word(&directive.name, "tcmod")
            || !directive
                .arguments
                .first()
                .is_some_and(|argument| is_word(argument, "scale"))
        {
            return Ok(None);
        }
        if arguments.len() != 3 {
            return Err(error(
                name_token.line,
                name_token.column,
                "tcMod scale requires exactly two finite values",
            ));
        }
        for token in &arguments[1..] {
            let value = word_from_token(token).parse::<f32>();
            if !matches!(value, Ok(value) if value.is_finite()) {
                return Err(error(
                    token.line,
                    token.column,
                    "tcMod scale values must be finite f32 numbers",
                ));
            }
        }
        Ok(Some([
            SourcePos {
                line: arguments[1].line,
                column: arguments[1].column,
            },
            SourcePos {
                line: arguments[2].line,
                column: arguments[2].column,
            },
        ]))
    }

    fn validate_scale_product(
        &self,
        directives: &[Directive],
        scale_positions: &[Option<[SourcePos; 2]>],
    ) -> Result<(), ShaderError> {
        let mut scale = [1.0_f32, 1.0_f32];
        for (directive, position) in directives.iter().zip(scale_positions) {
            let Some([x, y]) = scale_values(directive) else {
                continue;
            };
            for (axis, value) in [x, y].into_iter().enumerate() {
                scale[axis] *= value;
                if !scale[axis].is_finite() {
                    let position = position.map(|positions| positions[axis]);
                    return Err(error(
                        position.map_or(self.eof_line, |position| position.line),
                        position.map_or(self.eof_column, |position| position.column),
                        "tcMod scale product must remain finite",
                    ));
                }
            }
        }
        Ok(())
    }

    fn take_word(&mut self, message: &str) -> Result<String, ShaderError> {
        Ok(word_from_token(&self.take_word_token(message)?))
    }

    fn take_word_token(&mut self, message: &str) -> Result<Token, ShaderError> {
        let Some(token) = self.current().cloned() else {
            return Err(error(self.eof_line, self.eof_column, message));
        };
        if matches!(token.kind, TokenKind::Word(_)) {
            self.position += 1;
            Ok(token)
        } else {
            Err(error(token.line, token.column, message))
        }
    }

    fn expect_open(&mut self, message: &str) -> Result<(), ShaderError> {
        match self.current() {
            Some(Token {
                kind: TokenKind::OpenBrace,
                ..
            }) => {
                self.position += 1;
                Ok(())
            }
            Some(Token {
                kind: TokenKind::CloseBrace,
                line,
                column,
            }) => Err(error(*line, *column, "unexpected '}'")),
            Some(token) => Err(error(token.line, token.column, message)),
            None => Err(error(self.eof_line, self.eof_column, message)),
        }
    }

    fn skip_newlines(&mut self) {
        while matches!(self.current_kind(), Some(TokenKind::Newline)) {
            self.position += 1;
        }
    }

    fn is_recoverable_definition_header(&self, after_stage: bool) -> bool {
        // Shipped data has one missing definition-closing brace. Recover only
        // after a complete stage, at a new line's material-header-shaped word
        // followed directly (allowing newlines) by `{`; all other EOF/braces
        // remain fatal so malformed input is not silently accepted broadly.
        if !after_stage || !matches!(self.current_kind(), Some(TokenKind::Word(_))) {
            return false;
        }
        if self.position > 0 && !matches!(self.tokens[self.position - 1].kind, TokenKind::Newline) {
            return false;
        }
        let mut next = self.position + 1;
        while matches!(
            self.tokens.get(next).map(|token| &token.kind),
            Some(TokenKind::Newline)
        ) {
            next += 1;
        }
        matches!(
            self.tokens.get(next).map(|token| &token.kind),
            Some(TokenKind::OpenBrace)
        )
    }

    fn current(&self) -> Option<&Token> {
        self.tokens.get(self.position)
    }

    fn current_kind(&self) -> Option<&TokenKind> {
        self.current().map(|token| &token.kind)
    }

    fn current_error(&self, message: &str) -> ShaderError {
        self.current()
            .map(|token| error(token.line, token.column, message))
            .unwrap_or_else(|| error(self.eof_line, self.eof_column, message))
    }
}

fn word_from_token(token: &Token) -> String {
    match &token.kind {
        TokenKind::Word(value) => value.clone(),
        _ => String::new(),
    }
}

fn error(line: usize, column: usize, message: impl Into<String>) -> ShaderError {
    ShaderError {
        line,
        column,
        message: message.into(),
    }
}
