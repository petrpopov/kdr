//! YOLO «современное стекло» (`port.yolo.modern_glass`): стекло уровня прозрачнее и естественнее.
//!
//! {ВЫВ} У оригинала стекло рисуется не как стекло, а как набор слоёв Q3-шейдера: аддитивная подложка (`add`) прибавляет цвет окна к кадру, проход лайтмапа `DST_COLOR SRC_COLOR` умножает на 2·лайтмап весь кадр за стеклом, отражение (`tcGen reflection`) тоже прибавляется или умножается на весь кадр. Выходит почти молочное пятно. На мешах («переход-труба» `cr_glass` у «Перекрёстка 44» «Власти Закона») слой окна ещё и читает второй набор UV, которого у меша нет: вся труба берёт один тексель угла картинки (серый, непрозрачный) — [ДИЗ] `docs/render-tcmod-and-uv-sets.md` §2, порт тут рисует как оригинал.
//!
//! Что делает галка. Материал узнаётся ТОЛЬКО по данным ([`match_glass`]): стадия `tcGen reflection` + ровно одна текстура-«окно» со смешиванием по альфе (или аддитивная подложка, на которую окно сложено слоем) + необязательный лайтмап; нет анимированного `tcMod` (вода, мониторы), у окна нет проверки альфы (решётки, трафареты), а сама текстура окна действительно полупрозрачна (средняя альфа ниже [`MAX_PANE_ALPHA`]; предметы и тела с альфа-маской по краю не подходят). Окно с рамой без стадии отражения (остановка «Китайского квартала», `windowbigalpha`) тоже узнаётся — по профилю альфы текстуры ([`is_framed_pane`]), в том числе нарисованное непрозрачно (`ONE ZERO`); отражение для него берётся у стёкол того же уровня ([`donor_reflection`]), без них материал не трогается. Имён карт и материалов нет.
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

/// Как распределена альфа окна и насколько оно однотонно: по этому узнаётся «сплошная прозрачная плоскость» без стадии отражения.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PaneProfile {
    /// Доля пикселей с альфой ниже 0.1 (дыры: решётки, трафареты, мягкие края спрайтов).
    pub clear: f32,
    /// Доля пикселей с альфой в `[0.2, 0.9]` (сама прозрачная часть окна).
    pub translucent: f32,
    /// Доля пикселей с альфой выше 0.95 (рама).
    pub opaque: f32,
    /// Стандартное отклонение цвета по всем каналам: у окна-тонировки мало, у картинки (неоновая вывеска, афиша) много.
    pub colour_spread: f32,
}

/// Считает [`PaneProfile`] текстуры.
#[must_use]
pub fn pane_profile(texture: &DecodedTexture) -> PaneProfile {
    let pixels = texture.rgba.len() / 4;
    if pixels == 0 {
        return PaneProfile {
            clear: 0.0,
            translucent: 0.0,
            opaque: 1.0,
            colour_spread: 0.0,
        };
    }
    let (mut clear, mut translucent, mut opaque) = (0usize, 0usize, 0usize);
    let (mut sum, mut sum_squares) = (0.0f64, 0.0f64);
    for pixel in texture.rgba.chunks_exact(4) {
        let alpha = f32::from(pixel[3]) / 255.0;
        clear += usize::from(alpha < 0.1);
        translucent += usize::from((0.2..=0.9).contains(&alpha));
        opaque += usize::from(alpha > 0.95);
        for &channel in &pixel[..3] {
            let value = f64::from(channel);
            sum += value;
            sum_squares += value * value;
        }
    }
    let count = pixels as f64;
    let share = |part: usize| (part as f64 / count) as f32;
    let samples = count * 3.0;
    let mean = sum / samples;
    let variance = (sum_squares / samples - mean * mean).max(0.0);
    PaneProfile {
        clear: share(clear),
        translucent: share(translucent),
        opaque: share(opaque),
        colour_spread: variance.sqrt() as f32,
    }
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
    // Без отражения узнаётся только окно с рамой (`is_framed_pane`); кроме окна и лайтмапа в материале ничего быть не должно.
    let bare = reflections.is_empty();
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
                if bare {
                    return None;
                }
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
                // Без отражения окно может числиться непрозрачным (`ONE ZERO`): данные выбросили его альфу, а профиль текстуры ниже решает, окно ли это.
                let blend_ok = is_alpha_blend(&stage.blend)
                    || (bare && matches!(stage.blend, BlendMode::Opaque));
                if !blend_ok || stage.alpha_test.is_some() {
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
    let accepted = if bare {
        is_framed_pane(&pane_profile(window))
    } else {
        mean_alpha(window) <= MAX_PANE_ALPHA
    };
    accepted.then_some(pane)
}

/// Окно с рамой без стадии отражения: прозрачная середина, непрозрачная рама, без дыр и без «картинки» (автобусная остановка `windowbigalpha`). Сплошное полотно без рамы (вода, свет, туман), решётка с дырами и яркая вывеска — не окно.
#[must_use]
pub fn is_framed_pane(profile: &PaneProfile) -> bool {
    profile.clear <= 0.01
        && profile.translucent >= 0.75
        && (0.05..=0.25).contains(&profile.opaque)
        && profile.colour_spread <= 50.0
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

/// Итог попытки переписать материал.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Outcome {
    /// Не стекло: стадии не тронуты.
    Untouched,
    /// Переписано.
    Rewritten,
    /// Окно с рамой без отражения: стадии не тронуты, отражение добавится, когда у уровня найдётся образец ([`donor_reflection`]).
    NeedsReflection,
}

/// Образец отражения уровня: стадия `tcGen reflection` с самой частой текстурой среди уже переписанных стёкол (при равенстве — с меньшим номером текстуры). `None` — у уровня нет ни одного отражающего стекла.
pub(super) fn donor_reflection<'a>(
    stages: impl Iterator<Item = &'a PreparedStage>,
) -> Option<PreparedStage> {
    let mut by_texture: BTreeMap<usize, (usize, &PreparedStage)> = BTreeMap::new();
    for stage in stages.filter(|stage| stage.reflection && stage.reflection_fresnel > 0.0) {
        if let StageSource::Texture(texture) = stage.source {
            by_texture.entry(texture).or_insert((0, stage)).0 += 1;
        }
    }
    by_texture
        .into_values()
        .max_by_key(|(count, _)| *count)
        .map(|(_, stage)| stage.clone())
}

fn pane_stage_of(found: &GlassMatch) -> PreparedStage {
    PreparedStage {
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
    }
}

/// Переписывает стадии найденного материала. Окно с рамой без отражения (`GlassMatch::reflections` пуст) сразу не переписывается — [`Outcome::NeedsReflection`]; позже его дописывает [`add_reflection`].
pub(super) fn modernize(
    stages: &mut Vec<PreparedStage>,
    textures: &[Arc<DecodedTexture>],
) -> Outcome {
    let Some(found) = match_glass(stages, textures) else {
        return Outcome::Untouched;
    };
    if found.reflections.is_empty() {
        return Outcome::NeedsReflection;
    }
    let original = stages[found.pane_stage].clone();
    let mut out = Vec::with_capacity(1 + found.reflections.len());
    out.push(pane_stage_of(&found));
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
    Outcome::Rewritten
}

/// Достраивает окно с рамой без отражения: окно по UV поверхности (лайтмап убирается) и отражение по образцу уровня `donor`. `false` — материал оказался не тем (стадии не тронуты).
pub(super) fn add_reflection(
    stages: &mut Vec<PreparedStage>,
    textures: &[Arc<DecodedTexture>],
    donor: &PreparedStage,
) -> bool {
    let Some(found) = match_glass(stages, textures) else {
        return false;
    };
    if !found.reflections.is_empty() {
        return false;
    }
    let mut pane = pane_stage_of(&found);
    pane.zbias = stages[found.pane_stage].zbias;
    let mut reflection = donor.clone();
    reflection.depth_write = false;
    reflection.depth_equal = false;
    *stages = vec![pane, reflection];
    true
}
