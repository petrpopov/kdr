//! Методы `ShaderStage`: материал, генерации, смешивание, отсечение; разбор директив стадии.

use super::*;

impl ShaderStage {
    pub(super) fn base_material(&self) -> Option<BaseMaterial> {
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
    pub(super) fn render_stage(&self) -> Option<RenderStage> {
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

    /// `rgbGen`'s argument (recon Q1/Q2). An unrecognized argument (e.g. the zero-occurrence
    /// `identity`/`entity`/`lightingDiffuse`, or a malformed `wave` missing one of its four numeric
    /// parameters) falls back to [`RgbGen::None`], same as an absent directive.
    pub(super) fn rgb_gen(&self) -> RgbGen {
        gen_directive(
            &self.directives,
            "rgbgen",
            RgbGen::None,
            RgbGen::Wave,
            RgbGen::Vertex,
        )
    }

    /// `alphaGen`'s argument (recon Q1/Q2). Structurally identical to [`Self::rgb_gen`]; see
    /// [`AlphaGen`]'s doc comment for why it is still its own type.
    pub(super) fn alpha_gen(&self) -> AlphaGen {
        gen_directive(
            &self.directives,
            "alphagen",
            AlphaGen::None,
            AlphaGen::Wave,
            AlphaGen::Vertex,
        )
    }

    /// Every `tcMod rotate`/`scroll` directive in this stage, in source order (recon Q3).
    /// `tcMod scale` is excluded (handled separately by [`Self::accumulated_uv_scale`]); a
    /// malformed entry (wrong argument count, non-finite value) is skipped rather than rejecting
    /// the whole stage, matching this parser's general "preserve what we can, on a directive we
    /// choose not to model faithfully" posture.
    pub(super) fn dynamic_tcmod(&self) -> Vec<TcModEntry> {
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

    /// `zbias`'s literal integer argument, copied verbatim (recon Q4). `None` when absent or
    /// unparsable.
    pub(super) fn zbias(&self) -> Option<i32> {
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
    pub(super) fn accumulated_uv_scale(&self) -> [f32; 2] {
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

    pub(super) fn base_score(&self) -> Option<u8> {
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
    pub(super) fn has_bare_directive(&self, name: &str) -> bool {
        self.directives
            .iter()
            .any(|directive| is_word(&directive.name, name))
    }

    pub(super) fn has_lightmap(&self) -> bool {
        self.directives.iter().any(|directive| {
            (is_word(&directive.name, "map") || is_word(&directive.name, "clampmap"))
                && directive
                    .arguments
                    .first()
                    .is_some_and(|texture| is_word(texture, "$lightmap"))
        })
    }

    pub(super) fn has_reflection_tcgen(&self) -> bool {
        self.directives.iter().any(|directive| {
            is_word(&directive.name, "tcgen")
                && directive
                    .arguments
                    .first()
                    .is_some_and(|argument| is_word(argument, "reflection"))
        })
    }

    pub(super) fn has_blend(&self, source: &str, destination: &str) -> bool {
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
    pub(super) fn state(&self) -> StageState {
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
    pub(super) fn is_clampmap(&self) -> bool {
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
    pub(super) fn depthfunc_equal(&self) -> (bool, bool) {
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
    pub(super) fn literal_blend_mode(&self) -> BlendMode {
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
    pub(super) fn blend_mode(&self) -> (BlendMode, bool) {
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
    pub(super) fn alpha_test(&self) -> (Option<f32>, bool) {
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
pub(super) struct StageState {
    pub(super) blend: BlendMode,
    pub(super) blend_unmodeled: bool,
    pub(super) alpha_test: Option<f32>,
    pub(super) alpha_test_unmodeled: bool,
    pub(super) depth_write: bool,
    pub(super) depth_equal: bool,
    pub(super) depth_compare_unmodeled: bool,
    pub(super) clamp: bool,
}

/// Shared `rgbGen`/`alphaGen` argument parser (recon Q1/Q2): both directives resolve to the
/// same three shapes (`none`/`wave <func> <base> <amp> <phase> <freq>`/`vertex`), differing only
/// in which concrete enum they produce. `wave`'s five arguments (the function name plus four
/// numeric parameters) must all parse and be finite, or the whole directive falls back to `none`.
pub(super) fn gen_directive<T: Copy>(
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

pub(super) fn parse_blend_factor(word: &str) -> Option<BlendFactor> {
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
pub(super) fn classify_blend(source: BlendFactor, destination: BlendFactor) -> BlendMode {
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

pub(super) fn is_word(value: &str, expected: &str) -> bool {
    value.eq_ignore_ascii_case(expected)
}

pub(super) fn scale_values(directive: &Directive) -> Option<[f32; 2]> {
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
