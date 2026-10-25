//! Состояние отрисовки по стадиям: смешивание, отсечение, смещение глубины, анимация стадии, обёртки wgpu.

use super::*;

/// Состояние смешивания wgpu, которого просит один [`PipelineBlend`]. Общее для конвейеров по стадиям, прохода ореолов и `crate::level::skin_pass::SkinPass` (дедупликация конвейеров по `BlendMode`), чтобы все трое читали `blendfunc` одинаково.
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

/// Каким скомпилированным шейдером рисуется стадия: draw'ы [`PreparedDraw::folds_lightmap`] берут общий для уровня выбор «свёрнуто/не свёрнуто» без изменений (он не зависит от [`StageSource`]: единственная стадия унаследованного пути всегда несёт [`StageSource::Texture`] и никогда не отражение — `prepare_draw` всегда ставит `reflection: false`); любая другая стадия берёт [`ShaderKind::Reflection`], если несёт `tcGen reflection`, иначе — по своему [`StageSource`].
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

/// [`Floor::Sky`] никогда не пишет глубину, что бы ни разрешил его `.shader`: небо каждый кадр переносится на камеру, и его собственная глубина в clip-space ничего не говорит об окклюзии; с выключенной записью настоящая геометрия уровня всегда его перекрывает, в каком бы порядке непрозрачная корзина ни рисовалась (`draw_order` в `gpu.rs` непрозрачную корзину не сортирует вовсе).
pub(super) fn pipeline_key_for_stage(
    stage: &PreparedStage,
    folds_lightmap: bool,
    lightmap_present: bool,
    cull: CullMode,
    front_face: wgpu::FrontFace,
    floor: Floor,
) -> PipelineKey {
    // Проход двух текстур: план куска складывает слой только к стадии-карте без отражения.
    let shader = if stage.second.is_some() && !folds_lightmap && !stage.reflection {
        ShaderKind::FoldedPair
    } else {
        shader_kind_for(
            folds_lightmap,
            lightmap_present,
            stage.source,
            stage.reflection,
        )
    };
    PipelineKey {
        shader,
        blend: pipeline_blend(stage.blend),
        cull,
        front_face,
        depth_write: stage.depth_write && floor != Floor::Sky,
        depth_equal: stage.depth_equal,
        zbias: stage.zbias,
    }
}

/// `zbias` (D3D7 `SetRenderState(D3DRENDERSTATE_ZBIAS, ...)`) в состояние смещения глубины wgpu. РЕШЕНИЕ ПОРТА, а не восстановленный факт: оригинал копирует литерал `int` шейдера как есть без пересчёта компилятором (все поставочные случаи — ровно `-1`), D3D7 документирует `ZBIAS` как `0..16`, так что `-1` вне спецификации, а его настоящее поведение определял конкретный драйвер 2003 года — из кода `kdgame.exe` это не восстановить (вопрос драйвера, не кода движка). Порт читает наличие `zbias` как «подтянуть глубину стадии чуть к зрителю» — единственное чтение, имеющее зрительный смысл для декалей/эффектов, которые его используют (все 38 поставочных случаев — стадия 0 трассеров, вспышек и искр в `Shaders.sys/effects.shader`), — и масштабирует константу смещения на литерал, чтобы иной литерал (не поставлялся, но разбирается) давал пропорционально иное смещение, а не произвольное фиксированное.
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

/// Покадровая оценка одной [`PreparedStage`] с [`PreparedStage::has_per_frame_animation`] `true`: пара `tex_transform`/`color_multiplier`, считаемая на CPU, которую `GpuLevel::render` пишет в [`DrawUniform`] стадии каждый кадр. Один расчёт на CPU на draw на кадр повторяет оригинал — один вызов `SetRenderState`/`SetTransform` на стадию на draw, а не расчёт по вершине или фрагменту на GPU.
pub(super) fn evaluate_stage_animation(
    stage: &PreparedStage,
    clock_seconds: f32,
) -> ([f32; 16], [f32; 4]) {
    let mut color_multiplier = [1.0_f32, 1.0, 1.0, 1.0];
    if let RgbGen::Wave(spec) = stage.rgb_gen {
        // `sub_4B41E0`: «упаковывается СЕРЫМ RGB (R=G=B=байт)».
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

/// `clamp_round(value * 255.0, 0, 255)`, воспроизведено долей `[0.0, 1.0]` от 255 (байтовое квантование `sub_4B41E0`), чтобы множитель с CPU совпадал с байтовой точностью `D3DCOLOR` оригинала, а не пропускал сырое незажатое значение волны.
pub(super) fn quantize_wave_byte(value: f32) -> f32 {
    use crate::core::consts::BYTE_CHANNEL_MAX;
    f32::from(
        (value * BYTE_CHANNEL_MAX)
            .round()
            .clamp(0.0, BYTE_CHANNEL_MAX) as u8,
    ) / BYTE_CHANNEL_MAX
}

/// Складывает всю цепочку `tcMod` стадии (`scale`/`rotate`/`scroll`) в одну матрицу преобразования текстуры, вычисленную на `clock_seconds`; шейдер применяет её к UV вершины как есть.
///
/// {ДИЗ sub_4B3C80/sub_4B64C0} Порядок композиции: движок держит строчные векторы D3D и домножает накопитель справа (`acc = acc · entry`, `0x4B3EE1`: `push entry; push acc; push acc; call sub_4B64C0`), то есть первая запись файла действует на UV первой. В столбцовой форме glam это `acc = step * acc` в исходном порядке. Приоритета у директив нет: в поставке `scroll` бывает и до `rotate` (`COClub_CrystalShad`, `club_out.shader`), а `scale` — и до, и после `scroll`.
///
/// Перенос в строке 2 матрицы D3D (`a4[8]`, `a4[9]`) у двумерных UV умножается на третью компоненту входа, равную 1, — поэтому здесь он стоит в столбце переноса glam.
pub(super) fn tex_transform_matrix(tcmod: &[TcModEntry], clock_seconds: f32) -> [f32; 16] {
    let mut acc = Mat4::IDENTITY;
    for entry in tcmod {
        let step = match *entry {
            TcModEntry::Rotate { degrees_per_second } => {
                // angle = speed * time * pi/180, вращение вокруг центра UV (0.5,0.5).
                let angle = degrees_per_second * clock_seconds * std::f32::consts::PI / 180.0;
                Mat4::from_translation(Vec3::new(0.5, 0.5, 0.0))
                    * Mat4::from_rotation_z(angle)
                    * Mat4::from_translation(Vec3::new(-0.5, -0.5, 0.0))
            }
            TcModEntry::Scale { scale_uv } => {
                // Масштаб вокруг центра: u' = s·u + 0.5·(1 − s) (`0x4B3E9A`).
                Mat4::from_translation(Vec3::new(
                    0.5 - 0.5 * scale_uv[0],
                    0.5 - 0.5 * scale_uv[1],
                    0.0,
                )) * Mat4::from_scale(Vec3::new(scale_uv[0], scale_uv[1], 1.0))
            }
            TcModEntry::Scroll { speed_uv } => {
                // offset = speed * time, пишется прямо в строку переноса.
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

/// Замер конвенции навивки по корпусу охватывает лишь треугольники `general/basis` ([`Floor::Numbered`]) и там однозначно даёт `front_face: Cw` (98.46% односторонних). Тот же замер по геометрии расставленных объектов ([`Floor::Unassigned`]) в целом дал 80.4% / 19.4% — ниже планки 90/10, и там принудительно стоит `CullMode::None`, чтобы не рисовать каждый пятый треугольник объекта наизнанку при одном глобальном `front_face`.
///
/// Второй замер показал, что это агрегат не шумит по треугольникам, а бимодален ПО ОБЩЕМУ МЕШ-АССЕТУ (у 99.82% связных компонент нет внутренних конфликтов навивки вдоль общих рёбер), поэтому голосование большинства по куску безопасно там, где единый глобальный выбор нет — см. `super::winding`. Отсюда `cull` разрешается на draw по этому голосу ([`PreparedDraw::polarity`], считается один раз при подготовке в [`prepare_geometry`](crate::level::gpu::prepared::prepare_geometry)): кусок [`Floor::Unassigned`] с большинством уважает `cull` материала так же, как `general/basis`; кусок [`FrontFacePolarity::Ambiguous`] (~6.10% смешанных, вероятно намеренно двусторонние стекло/листва/декали) по-прежнему принудительно получает `CullMode::None`. [`Floor::Sky`] всегда двусторонний: навивка куба, следующего за камерой, не измерялась и отсечения для вида не требует.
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

/// [`wgpu::FrontFace`], парный к решению [`effective_cull`] для того же draw. `general/basis` ([`Floor::Numbered`]) и [`Floor::Sky`] держат единую конвенцию `Cw`, установленную замером навивки (небо всегда двустороннее, его лицевая сторона безразлична и зафиксирована в `Cw` лишь чтобы не плодить бессмысленную перестановку конвейера). Кусок [`Floor::Unassigned`] берёт собственную [`FrontFacePolarity`]: `MatchesBasis` — навивка куска согласуется с конвенцией basis (`Cw` и его лицевая сторона); `Reversed` — устойчиво расходится, и лицевая — `Ccw`. `super::winding` отмечает, что порт не знает, ошибкой авторов были навивка или нормали ~14% «Reversed», но ему и не нужно: флага полярности ассета достаточно, чтобы выбрать, что `cull back` значит для него. `Ambiguous` парится с `CullMode::None` в [`effective_cull`], поэтому лицевая сторона безразлична и фиксирована в `Cw`, как у неба.
pub(super) fn effective_front_face(floor: Floor, polarity: FrontFacePolarity) -> wgpu::FrontFace {
    match floor {
        Floor::Numbered(_) | Floor::Sky => wgpu::FrontFace::Cw,
        Floor::Unassigned => match polarity {
            FrontFacePolarity::Reversed => wgpu::FrontFace::Ccw,
            FrontFacePolarity::MatchesBasis | FrontFacePolarity::Ambiguous => wgpu::FrontFace::Cw,
        },
    }
}

/// Разрешение `nomipmap` по текстурам: `true` по индексу `i`, когда ЛЮБАЯ стадия ЛЮБОГО draw, сэмплирующего `prepared.textures[i]`, несёт [`PreparedStage::no_mipmap`]. Почему правило слияния «любой потребитель говорит `nomipmap`» — см. место вызова в [`GpuLevel::create`]. Индексирует защитно (`Vec::get_mut`), не предполагая, что индекс текстуры каждой стадии в диапазоне: сегодня это так ([`PreparedLevel::validate`] проверяет до этого), но крейт на путях данных обходится без паник.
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
            if let Some(SecondLayer {
                source: StageSource::Texture(index),
                no_mipmap: true,
                ..
            }) = stage.second
            {
                if let Some(flag) = flags.get_mut(index) {
                    *flag = true;
                }
            }
        }
    }
    flags
}

/// Какие индексы [`PreparedLevel::textures`] может когда-либо запросить `draw_one` у [`GpuLevel::render`] (`self.textures[stage.texture]`): каждый [`StageSource::Texture`] любой стадии любого [`PreparedDraw`], и ничего больше. [`PreparedLevel::with_characters`] сворачивает текстуры скинов тел в ЭТОТ ЖЕ пул по нормализованному ключу, поэтому текстура только персонажа (её сэмплирует лишь отдельная GPU-загрузка `crate::level::skin_pass::SkinPass`, но не draw уровня) всё равно занимает здесь слот; что этим набором пропускается — цикл создания текстур в [`GpuLevel::create`].
pub(super) fn texture_indices_sampled_by_draws(
    draws: &[PreparedDraw],
) -> std::collections::HashSet<usize> {
    draws
        .iter()
        .flat_map(|draw| draw.stages.iter().flat_map(PreparedStage::sampled_textures))
        .collect()
}

/// Прозрачная корзина (от дальнего к ближнему) — draw, у которого ПЕРВАЯ стадия — настоящее смешивание, или явный `surfaceparam trans`. {ДИЗ 0x418000 + 0x4B2E00 + 0x416BB0} Оригинал делит материалы на два прохода уровня по ОДНОМУ байту `material+1841` = признак смешивания нулевой стадии (`sub_4B2E00`: `this+1841 = this+100`): проход 0 рисует материалы без него (`flags & 8`), проход 1 — с ним. Поздние смешиваемые стадии (множитель лайтмапы `dst_color src_color` поверх непрозрачной базы — пол верхнего города) материал в проход 1 не переводят: он целиком идёт в проход 0, до гекс-накладки. [`BlendMode::ModulateOpaqueFallback`] первой стадии рисуется непрозрачным и прозрачным тоже не считается.
pub(super) fn draw_is_transparent(state: &MaterialState, stages: &[PreparedStage]) -> bool {
    state.trans
        || stages
            .first()
            .is_some_and(|stage| matches!(stage.blend, BlendMode::Blend { .. }))
}

/// Что для ТРАССЕРОВ лучей «прозрачно». Отличается от [`draw_is_transparent`] (порядок отрисовки) одним случаем: мультипроходная модуляция `DstColor×SrcColor` — это НЕПРОЗРАЧНАЯ геометрия с добивочными проходами (умножение на уже нарисованный кадр: свет/детализация, `general_multipass`), а не альфа-смесь. Иначе такие draw'ы целиком выпадали из трасс (`opaque_triangles`): улица верхнего города lift исчезала из игровой трассы, 1272 из 1276 вертикальных лучей над ходовыми гексами давали Miss, и клики по земле умирали. Рендер (4545/5038) по-прежнему сортирует такие draw'ы прозрачной очередью — трогаются только трассеры.
pub(super) fn trace_blocks(state: &MaterialState, stages: &[PreparedStage]) -> bool {
    let blocks = |blend: &BlendMode| match blend {
        BlendMode::Opaque => true,
        // Модуляция умножением — под проходом сплошная геометрия.
        BlendMode::Blend {
            source: BlendFactor::DstColor,
            ..
        }
        | BlendMode::ModulateOpaqueFallback { .. } => true,
        // Альфа-смесь — настоящая прозрачность (стекло и прочее).
        BlendMode::Blend { .. } => false,
    };
    // Слой на второй стадии судится по своему `blendFunc` из файла, как когда он был отдельным проходом: сложение в один проход — дело рендера, трассеры от него не меняются.
    !state.trans
        && stages.iter().any(|stage| {
            blocks(&stage.blend)
                || stage
                    .second
                    .as_ref()
                    .is_some_and(|second| blocks(&second.blend))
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

/// Что последний кадр основного прохода отправил в мир: считается для замеров и тестов отсечения.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DrawCounters {
    /// draw'ы, прошедшие фильтр этажей (до отсечения по пирамиде).
    pub floor_visible: usize,
    /// Из них отброшенные целиком вне пирамиды видимости.
    pub culled: usize,
    /// Отправленные draw'ы (после отсечения).
    pub submitted: usize,
    /// Вызовы `draw_indexed` геометрии уровня.
    pub draw_calls: usize,
    /// Реальные `set_pipeline` геометрии уровня (повторы того же конвейера не считаются).
    pub pipeline_sets: usize,
    /// Реальные `set_bind_group` геометрии уровня (группы 1 и 2).
    pub bind_group_sets: usize,
}

/// Наблюдаемые идентификаторы для герметичного дымового теста пересоздания.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuStats {
    pub buffers_generation: u64,
    pub textures_generation: u64,
    pub depth_generation: u64,
    /// Считает целиком сбросы кэша (смена формата поверхности), а не отдельные конвейеры; семантика прежнего одного слота, когда кэша ещё не было.
    pub pipeline_generation: u64,
    /// Различные перестановки `(shader, blend, cull, front_face, depth_write, depth_compare)` основного прохода, построенные сейчас для этого уровня. Для одностадийной модели ожидалось заметно меньше дюжины; многопроход растит число умеренно (каждая стадия общего draw — своя перестановка), и оно может вырасти ещё до 2 раз на уровнях, где есть материалы расставленных объектов и с `FrontFacePolarity::MatchesBasis`, и с `::Reversed` (настоящей карте худший случай не обязателен). Не включает один маленький конвейер present/blit (он ключуется только `frame.format` и не является перестановкой материала).
    pub live_pipelines: u64,
}
