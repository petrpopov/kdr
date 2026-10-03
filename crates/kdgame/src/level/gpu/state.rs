//! Состояние отрисовки по стадиям: смешивание, отсечение, смещение глубины, анимация стадии, обёртки wgpu.

use super::*;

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
pub(super) fn shader_kind_for(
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
pub(super) fn pipeline_key_for_stage(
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
/// (recon Q4). **Documented port decision, not a recovered fact**: the original copies the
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
pub(super) fn depth_bias_for(zbias: Option<i32>) -> wgpu::DepthBiasState {
    match zbias {
        Some(value) => wgpu::DepthBiasState {
            constant: value.saturating_mul(2),
            slope_scale: 0.0,
            clamp: 0.0,
        },
        None => wgpu::DepthBiasState::default(),
    }
}

/// per-frame evaluation for one [`PreparedStage`] with
/// [`PreparedStage::has_per_frame_animation`] `true`: the CPU-evaluated `tex_transform`/
/// `color_multiplier` pair `GpuLevel::render` writes into that stage's [`DrawUniform`] every
/// frame. Evaluating on the CPU once per draw per frame mirrors the original exactly -- one
/// `SetRenderState`/`SetTransform` call per stage per draw (recon Q1/Q3), not a per-vertex or
/// per-fragment GPU computation.
pub(super) fn evaluate_stage_animation(
    stage: &PreparedStage,
    clock_seconds: f32,
) -> ([f32; 16], [f32; 4]) {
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
pub(super) fn quantize_wave_byte(value: f32) -> f32 {
    f32::from((value * 255.0).round().clamp(0.0, 255.0) as u8) / 255.0
}

/// Composes this stage's dynamic `tcMod rotate`/`scroll` chain into one texture-transform matrix,
/// evaluated at `clock_seconds` (recon Q3). Applied to the UV AFTER the static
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
pub(super) fn tex_transform_matrix(tcmod: &[TcModEntry], clock_seconds: f32) -> [f32; 16] {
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

/// `SHADER-RENDER-STATE.md`'s winding-convention corpus measurement covers only
/// `general/basis` triangles -- [`Floor::Numbered`] draws -- and settles `front_face: Cw` there,
/// decisively (98.46% one-sided). M2.2/M2.6 re-ran the same measurement over placed-object
/// geometry ([`Floor::Unassigned`]) in aggregate and got 80.4% / 19.4%, short of the plan's 90/10
/// gate, and forced `CullMode::None` there unconditionally rather than risk rendering 1 in 5
/// object triangles inside-out under one global `front_face`.
///
/// The recon doc's "Object-mesh winding — second measurement round" found that aggregate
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
pub(super) fn effective_cull(
    cull: CullMode,
    floor: Floor,
    polarity: FrontFacePolarity,
) -> CullMode {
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
pub(super) fn effective_front_face(floor: Floor, polarity: FrontFacePolarity) -> wgpu::FrontFace {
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
pub(super) fn texture_no_mipmap_flags(draws: &[PreparedDraw], texture_count: usize) -> Vec<bool> {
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
pub(super) fn texture_indices_sampled_by_draws(
    draws: &[PreparedDraw],
) -> std::collections::HashSet<usize> {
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
pub(super) fn draw_is_transparent(state: &MaterialState, stages: &[PreparedStage]) -> bool {
    state.trans
        || stages
            .iter()
            .any(|stage| matches!(stage.blend, BlendMode::Blend { .. }))
}

/// (баг 18, lift): что для ТРАССЕРОВ лучей «прозрачно». Отличается от
/// [`draw_is_transparent`] (он про порядок отрисовки) одним случаем: мультипасс-модуляция
/// `DstColor×SrcColor` — это НЕПРОЗРАЧНАЯ геометрия с добивочными проходами (умножение на
/// уже нарисованный кадр: свет/детализация, `general_multipass`), а не альфа-смесь. Раньше
/// такие дроу целиком выпадали из трасс (`opaque_triangles`), и улица верхнего города lift
/// исчезала из gameplay-трейса: 1272 из 1276 вертикальных лучей над ходовыми гексами
/// ловили Miss, клики по земле умирали. Рендер (4545/5038) продолжает сортировать такие
/// дроу прозрачной очередью — трогаем только трассеры.
pub(super) fn trace_blocks(state: &MaterialState, stages: &[PreparedStage]) -> bool {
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

pub(super) fn wgpu_blend_factor(factor: BlendFactor) -> wgpu::BlendFactor {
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
