//! YOLO «современное стекло» (`port.yolo.modern_glass`): стекло уровня прозрачнее и естественнее.
//!
//! {ВЫВ} У оригинала стекло рисуется не как стекло, а как набор слоёв Q3-шейдера: аддитивная подложка (`add`) прибавляет цвет окна к кадру, проход лайтмапа `DST_COLOR SRC_COLOR` умножает на 2·лайтмап весь кадр за стеклом, отражение (`tcGen reflection`) тоже прибавляется или умножается на весь кадр. Выходит почти молочное пятно. На мешах («переход-труба» `cr_glass` у «Перекрёстка 44» «Власти Закона») слой окна ещё и читает второй набор UV, которого у меша нет: вся труба берёт один тексель угла картинки (серый, непрозрачный) — [ДИЗ] `docs/render-tcmod-and-uv-sets.md` §2, порт тут рисует как оригинал.
//!
//! Что делает галка. Материал узнаётся ТОЛЬКО по данным ([`match_glass`]): стадия `tcGen reflection` + ровно одна текстура-«окно» со смешиванием по альфе (или аддитивная подложка, на которую окно сложено слоем) + необязательный лайтмап; нет анимированного `tcMod` (вода, мониторы), у окна нет проверки альфы (решётки, трафареты), а сама текстура окна действительно полупрозрачна (средняя альфа ниже [`MAX_PANE_ALPHA`]; предметы и тела с альфа-маской по краю не подходят). Имён карт и материалов нет.
//!
//! Перепись такого материала: окно рисуется по UV поверхности (как у пересобранного движка ремастера 2.1) обычным смешиванием по альфе; подложка и проход лайтмапа убираются (стекло не затемняет и не пересвечивает то, что за ним); отражение прибавляется с коэффициентом Френеля ([`FRESNEL_GAIN`], `reflection.wgsl`): в лоб слабое, к краю сильнее. Выключенная галка не трогает ничего.

use super::*;

/// Окно с средней альфой выше этого порога — не стекло (альфа там лишь маска силуэта).
pub const MAX_PANE_ALPHA: f32 = 0.6;
/// Усиление отражения (`PreparedStage::reflection_fresnel`): значение Шлика в лоб ≈ 0.06, на скользящем взгляде ≈ 1.
pub const FRESNEL_GAIN: f32 = 2.2;
/// То же для отражения, которое у оригинала МНОЖИТ кадр (`DST_COLOR …`): такая текстура — маска/тон около серого, а не свет; прибавлять её как свет нельзя (белая маска дала бы белое стекло), поэтому слабее.
pub const FRESNEL_GAIN_MASK: f32 = 0.5;

/// Что нашли в материале: индексы стадий и текстура окна.
#[derive(Debug, Clone, PartialEq)]
pub struct GlassMatch {
    /// Стадии `tcGen reflection` (по порядку).
    pub reflections: Vec<usize>,
    /// Стадия, ЧЕЙ проход содержит окно: сама стадия-окно или аддитивная подложка со сложенным окном.
    pub pane_stage: usize,
    /// Текстура окна, её `clamp`, `no_mipmap` и цепочка `tcMod`.
    pub pane_texture: usize,
    pub pane_clamp: bool,
    pub pane_no_mipmap: bool,
    pub pane_tcmod: Vec<TcModEntry>,
}

fn is_alpha_blend(blend: &BlendMode) -> bool {
    matches!(
        blend,
        BlendMode::Blend {
            source: BlendFactor::SrcAlpha,
            destination: BlendFactor::InvSrcAlpha
        }
    )
}

fn is_additive(blend: &BlendMode) -> bool {
    matches!(
        blend,
        BlendMode::Blend {
            source: BlendFactor::One,
            destination: BlendFactor::One
        }
    )
}

/// Средняя альфа текстуры в `[0, 1]`.
#[must_use]
pub fn mean_alpha(texture: &DecodedTexture) -> f32 {
    let pixels = texture.rgba.len() / 4;
    if pixels == 0 {
        return 1.0;
    }
    let sum: u64 = texture
        .rgba
        .chunks_exact(4)
        .map(|pixel| u64::from(pixel[3]))
        .sum();
    (sum as f64 / (pixels as f64 * 255.0)) as f32
}

/// Узнаёт стекло по списку стадий и текстурам ([module docs](self)). `None` — материал не стекло.
#[must_use]
pub fn match_glass(
    stages: &[PreparedStage],
    textures: &[Arc<DecodedTexture>],
) -> Option<GlassMatch> {
    let reflections: Vec<usize> = stages
        .iter()
        .enumerate()
        .filter(|(_, stage)| stage.reflection && matches!(stage.source, StageSource::Texture(_)))
        .map(|(index, _)| index)
        .collect();
    if reflections.is_empty() {
        return None;
    }
    // Анимация (вода, бегущие огни) — не стекло.
    let dynamic = stages.iter().any(|stage| {
        stage.has_per_frame_animation()
            || stage
                .second
                .as_ref()
                .is_some_and(|second| second.tcmod.iter().any(TcModEntry::is_dynamic))
    });
    if dynamic {
        return None;
    }
    let mut pane: Option<GlassMatch> = None;
    for (index, stage) in stages.iter().enumerate() {
        if stage.reflection {
            continue;
        }
        let StageSource::Texture(texture) = stage.source else {
            // Проход лайтмапа — единственное, что разрешено рядом с окном.
            if stage.second.is_some() {
                return None;
            }
            continue;
        };
        if pane.is_some() {
            return None;
        }
        let found = match &stage.second {
            // Аддитивная подложка с окном, сложенным вторым слоем (`cr_glass`).
            Some(second) => {
                let StageSource::Texture(window) = second.source else {
                    return None;
                };
                if !is_additive(&stage.blend)
                    || !is_alpha_blend(&second.blend)
                    || stage.alpha_test.is_some()
                {
                    return None;
                }
                GlassMatch {
                    reflections: reflections.clone(),
                    pane_stage: index,
                    pane_texture: window,
                    pane_clamp: second.clamp,
                    pane_no_mipmap: second.no_mipmap,
                    pane_tcmod: second.tcmod.clone(),
                }
            }
            None => {
                if !is_alpha_blend(&stage.blend) || stage.alpha_test.is_some() {
                    return None;
                }
                GlassMatch {
                    reflections: reflections.clone(),
                    pane_stage: index,
                    pane_texture: texture,
                    pane_clamp: stage.clamp,
                    pane_no_mipmap: stage.no_mipmap,
                    pane_tcmod: stage.tcmod.clone(),
                }
            }
        };
        pane = Some(found);
    }
    let pane = pane?;
    let window = textures.get(pane.pane_texture)?;
    (mean_alpha(window) <= MAX_PANE_ALPHA).then_some(pane)
}

/// Умножает ли отражение кадр у оригинала (`DST_COLOR …`, модуляция).
fn is_modulate(blend: &BlendMode) -> bool {
    matches!(
        blend,
        BlendMode::ModulateOpaqueFallback { .. }
            | BlendMode::Blend {
                source: BlendFactor::DstColor,
                ..
            }
    )
}

/// Блендинг отражения: у карты по альфе — прибавка, взвешенная её альфой; иначе — прямая прибавка.
fn reflection_blend(original: &BlendMode) -> BlendMode {
    let additive_source = if is_alpha_blend(original) {
        BlendFactor::SrcAlpha
    } else {
        BlendFactor::One
    };
    BlendMode::Blend {
        source: additive_source,
        destination: BlendFactor::One,
    }
}

/// Переписывает стадии найденного материала; `true`, если переписал.
pub(super) fn modernize(stages: &mut Vec<PreparedStage>, textures: &[Arc<DecodedTexture>]) -> bool {
    let Some(found) = match_glass(stages, textures) else {
        return false;
    };
    let original = stages[found.pane_stage].clone();
    let mut out = Vec::with_capacity(1 + found.reflections.len());
    out.push(PreparedStage {
        source: StageSource::Texture(found.pane_texture),
        blend: BlendMode::Blend {
            source: BlendFactor::SrcAlpha,
            destination: BlendFactor::InvSrcAlpha,
        },
        uv_scale: [1.0, 1.0],
        alpha_test: None,
        depth_write: false,
        depth_equal: false,
        clamp: found.pane_clamp,
        reflection: false,
        no_mipmap: found.pane_no_mipmap,
        rgb_gen: RgbGen::None,
        alpha_gen: AlphaGen::None,
        tcmod: found.pane_tcmod.clone(),
        zbias: None,
        uv_set: StageUvSet::Surface,
        second: None,
        reflection_fresnel: 0.0,
    });
    for &index in &found.reflections {
        let mut reflection = stages[index].clone();
        reflection.reflection_fresnel = if is_modulate(&reflection.blend) {
            FRESNEL_GAIN_MASK
        } else {
            FRESNEL_GAIN
        };
        reflection.blend = reflection_blend(&reflection.blend);
        reflection.alpha_test = None;
        reflection.depth_write = false;
        reflection.depth_equal = false;
        out.push(reflection);
    }
    // Порядок «окно, затем отражение» не зависит от порядка в файле; `original` нужен только как ориентир для `zbias`.
    out[0].zbias = original.zbias;
    *stages = out;
    true
}
