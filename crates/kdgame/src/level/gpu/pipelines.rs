//! Конвейеры wgpu: шейдерные модули, варианты, гамма-рампа и вывод на экран.

use super::*;

/// Стабильный в пределах процесса отпечаток объекта wgpu (в wgpu 30 вместо `global_id`: `Hash` ресурса идёт по его внутреннему идентификатору).
fn identity<T: std::hash::Hash>(resource: &T) -> u64 {
    use std::hash::Hasher;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    resource.hash(&mut hasher);
    hasher.finish()
}

pub(super) fn create_shader_module(
    device: &wgpu::Device,
    file_name: &str,
) -> Arc<wgpu::ShaderModule> {
    let source = match file_name {
        "base_texture.wgsl" => include_str!("../base_texture.wgsl"),
        "lightmap.wgsl" => include_str!("../lightmap.wgsl"),
        "stage_lightmap.wgsl" => include_str!("../stage_lightmap.wgsl"),
        "reflection.wgsl" => include_str!("../reflection.wgsl"),
        "folded_pair.wgsl" => include_str!("../folded_pair.wgsl"),
        other => unreachable!("no such level shader module: {other}"),
    };
    shared(device, &format!("level:shader:{file_name}"), || {
        device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(file_name),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        })
    })
}

pub(super) fn create_pipeline_layout(
    device: &wgpu::Device,
    layouts: &Layouts,
    lightmapped: bool,
) -> Arc<wgpu::PipelineLayout> {
    shared(
        device,
        &format!("level:pipeline_layout:base:{lightmapped}"),
        || {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("level base texture"),
                bind_group_layouts: &[
                    Some(&layouts.camera),
                    Some(&layouts.texture),
                    Some(&layouts.draw),
                ],
                immediate_size: 0,
            })
        },
    )
}

/// Раскладка конвейера прохода двух текстур ([`ShaderKind::FoldedPair`]): та же, что у остальных, но группа текстур — [`Layouts::pair`].
pub(super) fn create_pair_pipeline_layout(
    device: &wgpu::Device,
    layouts: &Layouts,
) -> Arc<wgpu::PipelineLayout> {
    shared(device, "level:pipeline_layout:pair", || {
        device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("level texture pair"),
            bind_group_layouts: &[
                Some(&layouts.camera),
                Some(&layouts.pair),
                Some(&layouts.draw),
            ],
            immediate_size: 0,
        })
    })
}

/// Скомпилированные модули, которые может выбрать [`PipelineKey::shader`].
pub(super) struct Shaders<'a> {
    pub(super) texture: &'a Arc<wgpu::ShaderModule>,
    pub(super) folded_lightmap: Option<&'a Arc<wgpu::ShaderModule>>,
    pub(super) stage_lightmap: Option<&'a Arc<wgpu::ShaderModule>>,
    /// Компилируется безусловно (в отличие от двух выше): материал `tcGen reflection` не зависит от наличия у уровня атласа лайтмапа.
    pub(super) reflection: &'a Arc<wgpu::ShaderModule>,
    /// Проход двух текстур; компилируется безусловно (слой бывает и текстурой, и атласом).
    pub(super) folded_pair: &'a Arc<wgpu::ShaderModule>,
}

/// Строит по одному конвейеру на каждый различный ключ из `keys`, с дедупликацией. Зовётся один раз в [`GpuLevel::create`]: основные конвейеры потом перестраивать не нужно, потому что их целевой формат ([`LEVEL_COLOR_FORMAT`]) постоянен (решение о пространстве смешивания).
pub(super) fn build_pipelines(
    device: &wgpu::Device,
    pipeline_layout: &wgpu::PipelineLayout,
    pair_pipeline_layout: &wgpu::PipelineLayout,
    shaders: &Shaders<'_>,
    lightmapped: bool,
    keys: impl IntoIterator<Item = PipelineKey>,
) -> HashMap<PipelineKey, Arc<wgpu::RenderPipeline>> {
    let mut pipelines = HashMap::new();
    for key in keys {
        let layout = if key.shader == ShaderKind::FoldedPair {
            pair_pipeline_layout
        } else {
            pipeline_layout
        };
        // Конвейер живёт на устройство: ключ описывает всё, от чего он зависит (раскладка текстурной группы зависит от `lightmapped`, остальное лежит в `PipelineKey`, формат цели постоянен).
        pipelines.entry(key).or_insert_with(|| {
            shared(
                device,
                &format!("level:pipeline:{lightmapped}:{key:?}"),
                || create_pipeline_variant(device, shaders, layout, key),
            )
        });
    }
    pipelines
}

/// Одна перестановка `(shader, blend, cull, front_face, depth_write, depth_compare)` основного прохода уровня, всегда с целью постоянного [`LEVEL_COLOR_FORMAT`]. Корпусный замер устанавливает `front_face: Cw` и двусторонность по умолчанию (`cull_mode: None`) для `general/basis`; `key.cull` и `key.front_face` приходят сюда уже разрешёнными на draw через [`effective_cull`]/[`effective_front_face`] — как собственная [`FrontFacePolarity`] draw'а `Floor::Unassigned` выбирает `key.front_face` и как неоднозначная всё равно садится на `CullMode::None` независимо от материала, см. их доки.
pub(super) fn create_pipeline_variant(
    device: &wgpu::Device,
    shaders: &Shaders<'_>,
    pipeline_layout: &wgpu::PipelineLayout,
    key: PipelineKey,
) -> wgpu::RenderPipeline {
    let shader = match key.shader {
        ShaderKind::Texture => shaders.texture,
        // `Layouts::new`/`shader_kind_for` гарантируют, что их запрашивают, только когда у уровня есть атлас, то есть ровно когда `GpuLevel::create` их компилирует: `expect` документирует инвариант, а не восстановимое условие пути данных.
        ShaderKind::FoldedLightmap => shaders
            .folded_lightmap
            .expect("folded-lightmap pipeline requested without a lightmapped level"),
        ShaderKind::StageLightmap => shaders
            .stage_lightmap
            .expect("stage-lightmap pipeline requested without a lightmapped level"),
        ShaderKind::Reflection => shaders.reflection,
        ShaderKind::FoldedPair => shaders.folded_pair,
    };
    let blend = blend_state(key.blend);
    let cull_mode = match key.cull {
        CullMode::None => None,
        CullMode::Back => Some(wgpu::Face::Back),
        CullMode::Front => Some(wgpu::Face::Front),
    };
    // `LessEqual`, а не `Less`. Несколько стадий одного draw делят одинаковую фрагментную глубину (тот же треугольник, то же интерполированное значение); у каждой стадии после первой `ZWRITEENABLE` принудительно выключен, но глубина всё равно ТЕСТИРУЕТСЯ, так что простое сравнение `Less` не дало бы ни одной поздней стадии пройти против глубины, которую только что записала стадия 0. Подтверждено разведкой, а не просто допущение: она читает собственный бэкенд компилятора шейдеров (`sub_4B2E00` @ `0x4b2e00`), задающий покадровое поле `D3DRENDERSTATE_ZFUNC` — `v22 == 0` (depthFunc не задан, подавляющий случай) берёт `ZFUNC = 4 = D3DCMP_LESSEQUAL` напрямую, то есть `LessEqual` — собственное значение движка «по умолчанию, когда не задано», а не просто догадка о умолчании устройства D3D7.
    let depth_compare = if key.depth_equal {
        wgpu::CompareFunction::Equal
    } else {
        wgpu::CompareFunction::LessEqual
    };
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("level main pass"),
        layout: Some(pipeline_layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<GpuVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Float32x2, 3 => Float32x3],
            })],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_main"),
            targets: &[Some(wgpu::ColorTargetState {
                format: LEVEL_COLOR_FORMAT,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            // Установлено корпусным замером, а не преданием: треугольник `general/basis`, видимый со своей наружной стороны по сохранённой нормали, по часовой стрелке на экране в настоящем конвейере камеры/проекции порта в 99.998% случаев, так что `Cw` — лицевая сторона этой геометрии, и `effective_front_face` всегда разрешает draw'ы `general/basis` (`Floor::Numbered`) именно так. Теперь это не фиксировано на весь проход: `key.front_face` у draw'а расставленного объекта (`Floor::Unassigned`) берётся из голосования по собственному ассету `FrontFacePolarity` (док `effective_front_face`): второй замер показал, что агрегат 80.4%/19.4% бимодален по общему мешу-ассету, так что выбор на draw безопасен там, где единое глобальное значение не было.
            front_face: key.front_face,
            cull_mode,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: Some(key.depth_write),
            depth_compare: Some(depth_compare),
            stencil: Default::default(),
            // `zbias` — решение об отображении см. в доке `depth_bias_for`.
            bias: depth_bias_for(key.zbias),
        }),
        multisample: Default::default(),
        multiview_mask: None,
        cache: pipeline_cache(device).as_deref(),
    })
}

/// Rust-зеркало `gamma_ramp` из `present_blit.wgsl` (только для юнит-тестов — каждый кадр реально идёт шейдер). Восстановлено по сырому дизассемблеру `sub_4ACDA0` @ `0x4acda0` (SSE2-вид Hex-Rays для этой функции ненадёжен): формула оригинала на запись — `clamp(pow(i/255, 1/gamma_clamped) * 65535 - 1, 0, 65535)`, одинаково во все три (красный/зелёный/синий) 256-записных канальных массива LUT `SetGammaRamp`. Функция считает ту же форму `pow(x, 1/gamma)` аналитически над нормированным `[0,1]`, а не строит 256-записный 16-битный LUT (почему — комментарий шейдера), и отбрасывает восстановленное аддитивное смещение `-1/65535` — оно намного меньше одного шага 8-битного квантования, а его отбрасывание и делает `gamma == 1.0` здесь точным тождеством (у собственной рампы оригинала из-за смещения — не совсем).
#[cfg(test)]
pub(super) fn gamma_ramp(value: f32, gamma: f32) -> f32 {
    value.clamp(0.0, 1.0).powf(1.0 / gamma).clamp(0.0, 1.0)
}

/// Собственный uniform прохода present/blit: sRGB ли реальный `frame.format` вызывающего, и значит нужна ли байт-сохраняющая пред-коррекция `gamma_to_linear`, которую `present_blit.wgsl` применяет перед автоматическим sRGB-кодированием при записи; и `gamma` — показатель тоновой кривой `SetGammaRamp` оригинала по `system.video.gamma` (`sub_4ACDA0` @ `0x4acda0`, восстановленная формула — файловый комментарий шейдера), уже зажатый [`VideoConfig::gamma`](crate::core::config::VideoConfig::gamma).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct BlitUniform {
    pub(super) apply_gamma_to_linear: f32,
    pub(super) gamma: f32,
    pub(super) _padding: [f32; 2],
}

pub(super) fn create_blit_pipeline(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    shader: &wgpu::ShaderModule,
    pipeline_layout: &wgpu::PipelineLayout,
) -> Arc<wgpu::RenderPipeline> {
    // Конвейер показа зависит только от формата поверхности: он и есть ключ.
    shared(device, &format!("level:pipeline:blit:{format:?}"), || {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("level present blit"),
            layout: Some(pipeline_layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: pipeline_cache(device).as_deref(),
        })
    })
}

pub(super) fn create_blit_bind_group(
    device: &wgpu::Device,
    view: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
    uniform: &wgpu::Buffer,
    layout: &wgpu::BindGroupLayout,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("level present blit"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: uniform.as_entire_binding(),
            },
        ],
    })
}

/// Конвейер наложения поверх кадра уровня — общий у ореолов, теней, тел и частиц: один вершинный буфер `vertex`, `vs_main`/`fs_main`, список треугольников БЕЗ отсечения (у квада к камере, плоской декали и меша тела нет единой лицевой стороны с любого угла свободной камеры), глубина `LessEqual`, запись глубины — `depth_write`.
#[allow(clippy::too_many_arguments)]
pub(in crate::level) fn overlay_pipeline(
    device: &wgpu::Device,
    label: &str,
    shader: &wgpu::ShaderModule,
    pipeline_layout: &wgpu::PipelineLayout,
    vertex: wgpu::VertexBufferLayout<'_>,
    color_format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
    depth_write: bool,
) -> Arc<wgpu::RenderPipeline> {
    // Ключ — всё описание; шейдер и раскладку задают их номера (модули и раскладки сами живут в кеше устройства, номера стабильны).
    let key = format!(
        "overlay:{label}:{:?}:{:?}:{color_format:?}:{depth_format:?}:{blend:?}:{depth_write}:{vertex:?}",
        identity(shader),
        identity(pipeline_layout)
    );
    shared(device, &key, || {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(pipeline_layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_main"),
                buffers: &[Some(vertex)],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: color_format,
                    blend,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_format,
                depth_write_enabled: Some(depth_write),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: pipeline_cache(device).as_deref(),
        })
    })
}
