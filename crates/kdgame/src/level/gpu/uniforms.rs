//! Униформы и GPU-описания: камера, отрисовка, текстура, цель, ключ конвейера, вид шейдера.

use super::*;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct CameraUniform {
    pub(super) view_projection: [f32; 16],
    /// Собственная матрица вида камеры без проекции: `reflection.wgsl` нужно пространство вида отдельно от clip-пространства, чтобы вывести UV `tcGen reflection`, и читает его отсюда. Остальные шейдеры уровня лишние 64 байта игнорируют — каждый модуль WGSL объявляет только те поля `CameraUniform`, которые читает (`base_texture.wgsl`, `lightmap.wgsl` и `stage_lightmap.wgsl` по-прежнему объявляют лишь `view_projection`).
    pub(super) view: [f32; 16],
    /// Только диагностика ([`LightmapDebug`], `KDR_DEBUG_LIGHTMAP_ONLY`): при неотрицательном значении каждый сэмпл базовой текстуры ЗАМЕНЯЕТСЯ этим серым, так что до фреймбуфера доходит один запечённый член лайтмапа. `-1.0` (умолчание) шейдеры не трогает.
    pub(super) debug_base_override: f32,
    /// Явная добивка хвоста до кратного 16 байтам: правила uniform-раскладки WGSL требуют её, а `bytemuck::Pod` — чтобы у структуры Rust не было неявных дыр.
    pub(super) _padding: [f32; 3],
}

/// Диагностика `KDR_DEBUG_LIGHTMAP_ONLY`: рисует запечённый вклад лайтмапа уровня ОДИН, с плоским серым вместо каждой базовой текстуры. Отвечает на вопрос, на который обычный захват ответить не может: несёт ли атлас локальные пятна света под каждой лампой и интерьеры по комнатам, или ровную заливку. Это отладочное средство, НЕ режим точности: ничего в нём оригинал не воспроизводит.
///
/// Оба варианта также подавляют каждую стадию многопроходного draw, не являющуюся ни первой (базовой), ни стадией `$lightmap`, чтобы аддитивная или отражающая стадия не смыла результат.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LightmapDebug {
    /// Обычная отрисовка.
    #[default]
    Off,
    /// base := 1.0, поэтому показывается `2 * light` — ровно то, что умножение overbright движка даёт белой поверхности. Насыщается везде, где атлас выше 0.5.
    Overbright,
    /// base := 0.5, нейтраль overbright, поэтому показывается сырой тексель атласа без насыщения. По нему судят, есть ли пятна света вообще.
    Raw,
}

impl LightmapDebug {
    /// `KDR_DEBUG_LIGHTMAP_ONLY`: `raw` выбирает [`Self::Raw`]; любое другое непустое значение, кроме `0`/`off`, — [`Self::Overbright`]; не задано — [`Self::Off`].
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

    /// Что шейдеры читают как `CameraUniform::debug_base_override`.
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
    /// `1.0` — стадия читает второй набор UV вершины, пересчитанный [`Self::second_uv`] ([`StageUvSet::Second`]); `0.0` — первый. Читает только `base_texture.wgsl`.
    pub(super) uv_select: f32,
    /// Усиление Френеля для стадии `tcGen reflection` ([`PreparedStage::reflection_fresnel`]); `0.0` — как у оригинала. Читает только `reflection.wgsl`, остальные шейдеры поле игнорируют (на этом месте был `vec2` масштаба UV).
    pub(super) reflection_fresnel: f32,
    /// Фрагмент отбрасывается при `alpha <= alpha_ref`; `-1.0` отключает проверку.
    pub(super) alpha_ref: f32,
    /// `1.0` умножает на сэмплированный тексель лайтмапа как раньше; `0.0` подставляет нейтральное гамма-значение `0.5`, которое формула `base * light * 2` шейдера лайтмапа воспроизводит ровно как `base` (материал `nolightmap` без второй перестановки конвейера). Не-лайтмап конвейер это поле игнорирует.
    pub(super) lightmap_enable: f32,
    /// Вся цепочка `tcMod` стадии (`scale`/`rotate`/`scroll` по порядку файла), собранная в одну матрицу и применённая к UV вершины ({ДИЗ sub_4B3C80}); единичная матрица у стадии без `tcMod`. Лежит полной `mat4x4` (как собственное представление `model`), а не WGSL `mat3x3` — лишь чтобы обойти тонкости std140-добивки столбцов этого типа; шейдер читает обратно только `.xy` из `vec4(uv, 0.0, 1.0)`. Добавлена ПОСЛЕ `lightmap_enable` (а не вставлена раньше), чтобы прежнее объявление `DrawUniform` в `lightmap.wgsl`, читающее лишь первые четыре поля, продолжало компилироваться на том же буфере.
    pub(super) tex_transform: [f32; 16],
    /// Поштучный оттенок «серое плюс альфа» от `rgbGen`/`alphaGen wave` на draw, умножаемый на сэмплированный тексель во фрагментном шейдере; `[1.0, 1.0, 1.0, 1.0]` (пустое умножение, эквивалент `COLOROP/ALPHAOP = SELECTARG1` оригинала) у стадии без волнового `rgbGen`/`alphaGen`.
    pub(super) color_multiplier: [f32; 4],
    /// Пересчёт второго набора UV в координаты файла уровня: `(scale.u, scale.v, offset.u, offset.v)`; у `.mllev` — `(1, 1, 0, 0)`. Значим только при [`Self::uv_select`] `= 1`.
    pub(super) second_uv: [f32; 4],
    /// Цепочка `tcMod` слоя на второй стадии устройства ([`PreparedStage::second`]); единичная у прохода одной текстуры. Читает только `folded_pair.wgsl`; поля ниже добавлены в КОНЕЦ, остальные шейдеры объявляют префикс той же раскладки.
    pub(super) layer_transform: [f32; 16],
    /// Пересчёт второго набора UV для слоя-текстуры: `(scale.u, scale.v, offset.u, offset.v)`.
    pub(super) layer_uv: [f32; 4],
    /// `(операция, откуда UV слоя, 0, 0)`: операция — [`SecondUnitOp`] (`0` ADD, `1` MODULATE2X, `2` BLENDTEXTUREALPHA, `3` MODULATE); UV — `0` первый набор, `1` второй с [`Self::layer_uv`], `2` атлас лайтмапа (второй набор как есть).
    pub(super) layer_params: [f32; 4],
}

impl DrawUniform {
    /// `uv_select`/`second_uv` для набора UV стадии.
    /// Uniform стадии на показании часов `clock_seconds` — общий для создания и покадровой перезаписи.
    pub(super) fn for_stage(
        model: [f32; 16],
        stage: &PreparedStage,
        lightmap_enable: f32,
        clock_seconds: f32,
    ) -> Self {
        let (tex_transform, color_multiplier) = evaluate_stage_animation(stage, clock_seconds);
        let (uv_select, second_uv) = Self::uv_set_fields(stage.uv_set);
        let (layer_transform, layer_uv, layer_params) = match &stage.second {
            None => (
                Mat4::IDENTITY.to_cols_array(),
                [1.0, 1.0, 0.0, 0.0],
                [0.0; 4],
            ),
            Some(second) => {
                let op = match second.op {
                    SecondUnitOp::Add => 0.0,
                    SecondUnitOp::Modulate2x => 1.0,
                    SecondUnitOp::BlendTextureAlpha => 2.0,
                    SecondUnitOp::Modulate => 3.0,
                };
                let (from, layer_uv, transform) = match second.source {
                    // Атлас: второй набор как есть, без матрицы (`sub_4B4BC0`, тип 3).
                    StageSource::Lightmap => {
                        (2.0, [1.0, 1.0, 0.0, 0.0], Mat4::IDENTITY.to_cols_array())
                    }
                    StageSource::Texture(_) => {
                        let (select, layer_uv) = Self::uv_set_fields(second.uv_set);
                        (
                            select,
                            layer_uv,
                            tex_transform_matrix(&second.tcmod, clock_seconds),
                        )
                    }
                };
                (transform, layer_uv, [op, from, 0.0, 0.0])
            }
        };
        Self {
            model,
            uv_select,
            reflection_fresnel: stage.reflection_fresnel,
            // Нет alphaFunc или неразобранное написание отключает отбрасывание.
            alpha_ref: stage.alpha_test.unwrap_or(-1.0),
            lightmap_enable,
            tex_transform,
            color_multiplier,
            second_uv,
            layer_transform,
            layer_uv,
            layer_params,
        }
    }

    pub(super) fn uv_set_fields(uv_set: StageUvSet) -> (f32, [f32; 4]) {
        match uv_set {
            StageUvSet::Surface => (0.0, [1.0, 1.0, 0.0, 0.0]),
            StageUvSet::Second { scale, offset } => {
                (1.0, [scale[0], scale[1], offset[0], offset[1]])
            }
        }
    }
}

/// Одна разрешённая, готовая к GPU стадия [`GpuDraw`], зеркало [`PreparedStage`] со своим конвейером, ссылкой на текстуру и uniform-bind group на стадию («один draw на стадию»).
pub(super) struct GpuStageDraw {
    /// Индекс в [`GpuLevel::textures`]. Для стадии [`StageSource::Lightmap`] это произвольная допустимая текстура ТОГО ЖЕ draw (её bind group несёт атлас независимо от базовой текстуры, док [`StageSource`]) — конкретно собственная [`PreparedDraw::texture`] владельца.
    pub(super) texture: usize,
    /// Какой из двух вариантов bind group текстуры брать: `true` — сэмплер clamp-to-edge, `false` — repeat. Для стадии [`StageSource::Lightmap`] бессмысленно (атлас всегда использует собственный выделенный clamp-сэмплер независимо от флага).
    pub(super) clamp: bool,
    /// Считается один раз; каждый кадр ищется в [`GpuLevel::pipelines`], а не пересчитывается.
    pub(super) pipeline_key: PipelineKey,
    /// Uniform каждого draw пишется один раз при создании и больше не меняется, КРОМЕ draw'а [`Floor::Sky`]: [`GpuLevel::render`] каждый кадр переписывает здесь только его поле `model`, чтобы куб оставался центрированным на текущей позиции камеры (док `Floor::Sky`).
    pub(super) uniform: UniformSlot,
    pub(super) bind_group: wgpu::BindGroup,
    /// Группа текстур прохода двух текстур ([`ShaderKind::FoldedPair`]): база в привязках 0/1, слой второй стадии (текстура или атлас) — в 2/3. `None` у прохода одной текстуры — тогда берётся группа [`GpuTexture`].
    pub(super) pair_bind_group: Option<wgpu::BindGroup>,
}

/// Участок буфера: draw уровня лежат в общих буферах (вершины и индексы всех draw одной сборки — по одному буферу), а не в двух буферах на draw.
#[derive(Clone)]
pub(super) struct BufferRange {
    pub(super) buffer: Arc<wgpu::Buffer>,
    pub(super) offset: u64,
    pub(super) size: u64,
}

impl BufferRange {
    pub(super) fn slice(&self) -> wgpu::BufferSlice<'_> {
        self.buffer.slice(self.offset..self.offset + self.size)
    }
}

pub(super) struct GpuDraw {
    pub(super) vertex: BufferRange,
    pub(super) index: BufferRange,
    pub(super) indices: u32,
    /// Все стадии, которые выполняет этот draw, по порядку, над теми же вершинным/индексным буферами. Всегда хотя бы одна запись.
    pub(super) stages: Vec<GpuStageDraw>,
    /// Относится ли draw к проходу прозрачных от дальнего к ближнему, а не к сгруппированному по материалам проходу непрозрачных: настоящее альфа-смешивание на ЛЮБОЙ стадии или явный `surfaceparam trans`.
    pub(super) transparent: bool,
    /// К какому этажу относится draw; фильтруется по [`FloorVisibility`] каждый кадр.
    pub(super) floor: Floor,
    /// Ящик вершин в локальных координатах (до `model`): по нему draw отсекается по пирамиде видимости. `None` — отсекать нельзя (небо, пустая геометрия, нечисловые координаты).
    pub(super) local_box: Option<(Vec3, Vec3)>,
}

/// Два варианта GPU-bind group декодированной текстуры: одинаковые view текстуры и (когда у уровня есть атлас) одинаковые view/сэмплер атласа, различающиеся только сэмплером базовой текстуры — repeat (`map`) или clamp-to-edge (`clampmap`). Оба строятся заранее, чтобы выбор сэмплера на стадию не давал перестановки конвейера.
pub(super) struct GpuTexture {
    pub(super) _texture: Arc<CachedTexture>,
    /// View всех mip-уровней — для групп прохода двух текстур, которые собираются по паре текстур.
    pub(super) view: wgpu::TextureView,
    pub(super) wrap_bind_group: wgpu::BindGroup,
    pub(super) clamp_bind_group: wgpu::BindGroup,
}

pub(super) struct Depth {
    pub(super) _texture: wgpu::Texture,
    pub(super) view: wgpu::TextureView,
}

/// Собственная промежуточная цель рендера уровня фиксированного формата: каждый draw материала/стадии рисуется сюда в [`LEVEL_COLOR_FORMAT`], какой бы формат ни был у настоящей поверхности вызывающего (`frame.format`). [`GpuLevel::render`] разрешает её в `frame.color` финальным полноэкранным блитом, сохраняющим байты даже при sRGB `frame.format` (см. `present_blit.wgsl`).
pub(super) struct ColorTarget {
    pub(super) _texture: wgpu::Texture,
    pub(super) view: wgpu::TextureView,
}

/// Какой скомпилированный модуль шейдера выбирает [`PipelineKey`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum ShaderKind {
    /// Сквозной проход одной текстуры (`base_texture.wgsl`): неизменный draw без лайтмапа и каждая обычная стадия с именованной текстурой общего многопроходного draw.
    Texture,
    /// Свёрнутое умножение базы и лайтмапа с 2× overbright (`lightmap.wgsl`) — унаследованный одностадийный путь draw ([`PreparedDraw::folds_lightmap`]), когда у уровня есть атлас (быстрый путь).
    FoldedLightmap,
    /// Обычная стадия `$lightmap` общего многопроходного draw (`stage_lightmap.wgsl`): сэмплирует атлас через `lm_uv`, смешивается с фреймбуфером как обычно — НЕ свёртка.
    StageLightmap,
    /// Стадия `tcGen reflection` общего многопроходного draw (`reflection.wgsl`): вершинный шейдер выводит собственный UV из вектора отражения в пространстве вида вместо хранимого UV вершины, затем сэмплирует обычную именованную текстуру. Приоритетнее [`Self::Texture`]/[`Self::StageLightmap`] для стадии с [`PreparedStage::reflection`]; в поставочном корпусе она не сочетается с [`StageSource::Lightmap`] в одной стадии.
    Reflection,
    /// Проход двух текстур (`folded_pair.wgsl`): стадия и слой, сложенный с ней на вторую стадию устройства ([`PreparedStage::second`]), одним draw-вызовом с состоянием первой стадии. Своя раскладка группы текстур (всегда четыре привязки), поэтому и своя раскладка конвейера.
    FoldedPair,
}

/// Часть состояния стадии, которая действительно меняет `wgpu::RenderPipeline`. `alpha_test` — uniform на стадию, а не перестановка конвейера; `trans`/`nonsolid`/`clamp` до конвейера не доходят (`clamp` вместо этого выбирает bind group). Сворачивает [`BlendMode::ModulateOpaqueFallback`] в [`PipelineBlend::Opaque`], поскольку унаследованный одностадийный путь рисует его непрозрачным (осознанное исключение). `front_face` меняется по [`FrontFacePolarity`] draw'а у draw'ов [`Floor::Unassigned`] — в отличие от остальных полей, он не фиксирован на весь проход рендера; см. [`effective_front_face`]. `zbias` входит в ключ, а не uniform на draw, поскольку [`wgpu::DepthStencilState::bias`] — свойство времени конвейера в wgpu, как и собственный `SetRenderState(D3DRENDERSTATE_ZBIAS, ...)` оригинала; отображение порта и почему оно принято — [`depth_bias_for`] (оригинал оставляет смысл внеспецификационного `-1` драйверу D3D7).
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
