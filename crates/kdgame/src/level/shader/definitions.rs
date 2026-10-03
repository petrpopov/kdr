//! Методы `ShaderFile` и `ShaderDef`: поиск определений, выбор стадий.

use super::*;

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
        // Item 2: read directly off the selected stage rather than threading through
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
    pub(super) fn selected_base_stage(&self) -> Option<(&ShaderStage, BaseMaterial)> {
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
    pub(super) fn cull(&self) -> (CullMode, bool) {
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
    pub(super) fn has_surfaceparam(&self, flag: &str) -> bool {
        self.directives.iter().any(|directive| {
            is_word(&directive.name, "surfaceparam")
                && directive
                    .arguments
                    .iter()
                    .any(|argument| is_word(argument, flag))
        })
    }
}
