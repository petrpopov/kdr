//! Создание `GpuLevel` на устройстве wgpu: `GpuLevel::create`.

use super::*;

impl GpuLevel {
    pub fn create(frame: &GpuFrame<'_>, prepared: &PreparedLevel) -> Result<Self, GpuError> {
        // Трасса затенения ореолов считается рядом с остальной сборкой: обход всех треугольников карты долог и никак не связан с вызовами видеокарты.
        std::thread::scope(|scope| {
            let needs_occlusion = !prepared.halos.is_empty() && prepared.halo_material.is_some();
            let occlusion =
                scope.spawn(move || needs_occlusion.then(|| occlusion_geometry(prepared)));
            Self::build(frame, prepared, move || {
                occlusion
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
                    .unwrap_or_default()
            })
        })
    }

    fn build(
        frame: &GpuFrame<'_>,
        prepared: &PreparedLevel,
        occlusion: impl FnOnce() -> WorldTrace,
    ) -> Result<Self, GpuError> {
        cache::begin_build(frame.device);
        let limits = frame.device.limits();
        validate_gpu_requirements(prepared, frame.width, frame.height, &limits)?;
        let lightmapped = prepared.lightmap.is_some();
        let layouts = Layouts::new(frame.device, lightmapped);
        let pipelines = create_level_pipelines(frame.device, prepared, &layouts, lightmapped);
        let depth = create_depth(frame.device, frame.width, frame.height, &limits)?;
        let color = create_color_target(frame.device, frame.width, frame.height, &limits)?;
        let samplers = create_level_samplers(frame.device);
        let lightmap_texture = prepared
            .lightmap
            .as_ref()
            .map(|atlas| create_plain_texture(frame.device, frame.queue, atlas, &limits))
            .transpose()?;
        let lightmap_view = lightmap_texture
            .as_ref()
            .map(|texture| texture.create_view(&Default::default()));
        let lightmap_binding = lightmap_view.as_ref().map(|view| LightmapBinding {
            view,
            sampler: &samplers.lightmap,
        });
        let texture_slots = pool_texture_slots(prepared);
        let textures = texture_slots
            .iter()
            .enumerate()
            .map(|(index, slot)| {
                create_slot_texture(
                    frame,
                    prepared,
                    index,
                    slot,
                    &samplers,
                    &layouts,
                    &limits,
                    lightmap_binding.as_ref(),
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        let (camera_buffer, camera_bind_group) = create_camera_resources(frame.device, &layouts);
        let mut stage_uniforms = StageUniforms::new(frame.device);
        // Вершины и индексы всех draw — в двух общих буферах.
        let draw_refs: Vec<&PreparedDraw> = prepared.draws.iter().collect();
        let draw_buffers = create_draw_buffers(frame.device, &draw_refs, &limits)?;
        let draws = prepared
            .draws
            .iter()
            .zip(draw_buffers)
            .map(|(draw, buffers)| {
                let pair = PairSources {
                    layout: &layouts.pair,
                    textures: &textures,
                    repeat: &samplers.repeat,
                    clamp: &samplers.clamp,
                    lightmap: lightmap_binding.as_ref(),
                };
                create_draw_with_buffers(
                    frame.device,
                    draw,
                    buffers,
                    &layouts.draw,
                    &pair,
                    lightmapped,
                    &mut stage_uniforms,
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        let live_pipelines = pipelines.len() as u64;
        let ground_floor = prepared
            .draws
            .iter()
            .filter_map(|draw| match draw.floor {
                Floor::Numbered(number) => Some(number),
                Floor::Unassigned | Floor::Sky => None,
            })
            .min();
        let BlitResources {
            shader: blit_shader,
            bind_group_layout: blit_bind_group_layout,
            pipeline_layout: blit_pipeline_layout,
            pipeline: blit_pipeline,
            uniform: blit_uniform,
            bind_group: blit_bind_group,
        } = create_blit_resources(frame, &color, &samplers.color);
        let halo_pass = create_halo_pass(frame, prepared, &layouts.camera, occlusion);
        let particle_pass = create_particle_pass(frame, prepared, &layouts.camera);
        let event_particle_pass = create_event_particle_pass(frame, prepared, &layouts.camera);
        // Имя материала -> индекс его группы в проходе выше. Менеджер эффектов знает про материал только его имя из колонки 4 `3DEffects.txt`, а проход адресуется индексом.
        let event_material_index: BTreeMap<String, usize> = prepared
            .event_particle_materials
            .iter()
            .enumerate()
            .map(|(index, material)| (material.name.clone(), index))
            .collect();
        let character_pass = create_character_pass(frame, prepared, &layouts.camera, None);
        let shadow_pass = create_shadow_pass(frame, prepared, &layouts.camera);
        let grid_pass = create_grid_pass(frame, prepared, &layouts.camera);
        cache::finish_build(frame.device);
        Ok(Self {
            format: frame.format,
            depth_size: (frame.width, frame.height),
            render_scale: 100,
            world_resolution: None,
            depth,
            color,
            samplers,
            device_id: frame.device.clone(),
            layouts,
            lightmap_view,
            prepared_lightmap: prepared.lightmap.clone(),
            texture_slots,
            prepared_halo_material: prepared.halo_material.clone(),
            prepared_particle_materials: Arc::clone(&prepared.particle_materials),
            prepared_event_particle_materials: Arc::clone(&prepared.event_particle_materials),
            full_build: true,
            population_fresh: true,
            population_stale: false,
            pipelines,
            lightmapped,
            _lightmap: lightmap_texture,
            camera_buffer,
            camera_bind_group,
            draws,
            stage_uniforms,
            textures,
            ground_floor,
            blit_shader,
            blit_bind_group_layout,
            blit_pipeline_layout,
            blit_pipeline,
            blit_uniform,
            blit_bind_group,
            prepared_draws: Arc::clone(&prepared.draws),
            prepared_textures: Arc::clone(&prepared.textures),
            prepared_texture_keys: Arc::clone(&prepared.texture_keys),
            prepared_bounds: prepared.bounds,
            debug_lightmap: LightmapDebug::from_env(),
            halo_pass,
            prepared_halos: Arc::clone(&prepared.halos),
            particle_pass,
            prepared_particles: Arc::clone(&prepared.particles),
            event_particle_pass,
            event_material_index,
            modern_fx: None,
            modern_fx_pending: None,
            character_pass,
            prepared_character_kinds: Arc::clone(&prepared.character_kinds),
            prepared_characters: Arc::clone(&prepared.characters),
            shadow_pass,
            prepared_shadow_material: prepared.shadow_material.clone(),
            grid_pass,
            prepared_grid_materials: Arc::clone(&prepared.grid_materials),
            pending_grid_overlay: None,
            pending_visibility_contours: None,
            ui_pass: None,
            pending_ui: crate::level::ui::UiFrame::default(),
            pending_curtain: false,
            pending_character_overrides: Vec::new(),
            pending_draw_model_overrides: Vec::new(),
            pending_scattered_items: None,
            draw_model_overrides: BTreeMap::new(),
            view_culling: true,
            draw_counters: std::cell::Cell::new(DrawCounters::default()),
            pending_character_action_overrides: Vec::new(),
            pending_character_action_clip_overrides: Vec::new(),
            pending_character_action_restores: Vec::new(),
            pending_character_stance_pools: Vec::new(),
            pending_character_held_kinds: Vec::new(),
            pending_character_kinds: Vec::new(),
            hidden_character: None,
            unseen_characters: std::collections::HashSet::new(),
            unthrottled_characters: Vec::new(),
            stats: GpuStats {
                buffers_generation: 1,
                textures_generation: 1,
                depth_generation: 1,
                pipeline_generation: 1,
                live_pipelines,
            },
        })
    }
}

/// Шейдеры, раскладка конвейера и по конвейеру на каждый ключ стадий всех дроу.
fn create_level_pipelines(
    device: &wgpu::Device,
    prepared: &PreparedLevel,
    layouts: &Layouts,
    lightmapped: bool,
) -> HashMap<PipelineKey, Arc<wgpu::RenderPipeline>> {
    compile_level_pipelines(
        device,
        layouts,
        lightmapped,
        level_pipeline_keys(prepared, lightmapped),
    )
}

/// Ключи конвейеров всех стадий всех дроу уровня (с повторами — их сводит [`build_pipelines`]).
pub(super) fn level_pipeline_keys(prepared: &PreparedLevel, lightmapped: bool) -> Vec<PipelineKey> {
    prepared
        .draws
        .iter()
        .flat_map(|draw| {
            let cull = effective_cull(draw.state.cull, draw.floor, draw.polarity);
            let front_face = effective_front_face(draw.floor, draw.polarity);
            draw.stages.iter().map(move |stage| {
                pipeline_key_for_stage(
                    stage,
                    draw.folds_lightmap,
                    lightmapped,
                    cull,
                    front_face,
                    draw.floor,
                )
            })
        })
        .collect()
}

/// Компилирует шейдеры уровня и строит конвейер на каждый ключ `keys`.
pub(super) fn compile_level_pipelines(
    device: &wgpu::Device,
    layouts: &Layouts,
    lightmapped: bool,
    keys: Vec<PipelineKey>,
) -> HashMap<PipelineKey, Arc<wgpu::RenderPipeline>> {
    let texture_shader = create_shader_module(device, "base_texture.wgsl");
    let folded_lightmap_shader = lightmapped.then(|| create_shader_module(device, "lightmap.wgsl"));
    let stage_lightmap_shader =
        lightmapped.then(|| create_shader_module(device, "stage_lightmap.wgsl"));
    // Компилируется безусловно: материал `tcGen reflection` не зависит от наличия у уровня атласа лайтмапа.
    let reflection_shader = create_shader_module(device, "reflection.wgsl");
    let folded_pair_shader = create_shader_module(device, "folded_pair.wgsl");
    let pipeline_layout = create_pipeline_layout(device, layouts, lightmapped);
    let pair_pipeline_layout = create_pair_pipeline_layout(device, layouts);
    let shaders = Shaders {
        texture: &texture_shader,
        folded_lightmap: folded_lightmap_shader.as_ref(),
        stage_lightmap: stage_lightmap_shader.as_ref(),
        reflection: &reflection_shader,
        folded_pair: &folded_pair_shader,
    };
    build_pipelines(
        device,
        &pipeline_layout,
        &pair_pipeline_layout,
        &shaders,
        lightmapped,
        keys,
    )
}

/// Юниформ камеры и его bind group.
fn create_camera_resources(
    device: &wgpu::Device,
    layouts: &Layouts,
) -> (wgpu::Buffer, wgpu::BindGroup) {
    let camera_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("level camera"),
        contents: bytemuck::bytes_of(&CameraUniform::zeroed()),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });
    let camera_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("level camera"),
        layout: &layouts.camera,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: camera_buffer.as_entire_binding(),
        }],
    });
    (camera_buffer, camera_bind_group)
}

/// Сэмплеры уровня.
pub(super) struct LevelSamplers {
    pub(super) color: Arc<wgpu::Sampler>,
    /// Показ мира, нарисованного в уменьшенной цели ([`GpuLevel::set_render_scale`]): билинейно, иначе увеличение даёт квадратные ступени.
    pub(super) color_smooth: Arc<wgpu::Sampler>,
    pub(super) repeat: Arc<wgpu::Sampler>,
    pub(super) clamp: Arc<wgpu::Sampler>,
    pub(super) lightmap: Arc<wgpu::Sampler>,
}

fn create_level_samplers(device: &wgpu::Device) -> LevelSamplers {
    let color = shared(device, "level:sampler:color", || {
        device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("level present sampler"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        })
    });
    let color_smooth = shared(device, "level:sampler:color_smooth", || {
        device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("level present smooth sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        })
    });
    // Трилинейный (linear mag/min, linear между mip-уровнями) — в отличие от прежнего точечного умолчания, теперь это важно, раз базовая текстура может нести больше одного mip-уровня. Ничто здесь не зависит от того, получили ли текстуры ИМЕННО ЭТОГО уровня больше одного уровня: одноуровневая текстура (`nomipmap` или база без mip-уровней) сэмплирует свой единственный уровень одинаково при любом `mipmap_filter`, так что одна пара сэмплеров покрывает оба случая.
    let repeat = shared(device, "level:sampler:repeat", || {
        device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("level repeat sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        })
    });
    // Та же текстура, адресуемая сэмплером clamp-to-edge вместо repeat для стадий `clampmap` — выбор bind group, а не перестановка конвейера.
    let clamp = shared(device, "level:sampler:clamp", || {
        device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("level clamp sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        })
    });
    // Атлас — один упакованный лист заплаток по поверхностям, поэтому он обязан clamp'ить, а не повторяться (завёрнутый сэмпл затёк бы в чужую заплатку), и фильтроваться линейно, так как его тексели на экране намного крупнее текселей базовой текстуры.
    let lightmap = shared(device, "level:sampler:lightmap", || {
        device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("level lightmap sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        })
    });
    LevelSamplers {
        color,
        color_smooth,
        repeat,
        clamp,
        lightmap,
    }
}

/// Что лежит в одной ячейке пула текстур уровня на видеокарте. Ячейка, которую не сэмплирует ни один дроу, держит крошечную шахматку (`source: None`).
#[derive(Clone)]
pub(super) struct TextureSlot {
    pub(super) source: Option<Arc<DecodedTexture>>,
    pub(super) no_mipmap: bool,
}

impl TextureSlot {
    /// Та же ли это ячейка: та же декодированная текстура (`Arc`) или обе шахматки, тот же выбор `nomipmap`.
    pub(super) fn same_as(&self, other: &Self) -> bool {
        self.no_mipmap == other.no_mipmap
            && match (&self.source, &other.source) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
    }
}

/// Пул текстур уровня: ячейка на каждую текстуру `prepared.textures`.
pub(super) fn pool_texture_slots(prepared: &PreparedLevel) -> Vec<TextureSlot> {
    // Разрешение `nomipmap` по текстурам, слитое по каждой стадии каждого draw, который её сэмплирует. «Любой потребитель говорит `nomipmap`» побеждает «какой-то другой потребитель той же текстуры не говорит»: генерировать mip-цепочку, которой оригинал не строил, — большее отклонение, чем отказаться генерировать ту, которую обычный потребитель той же текстуры принял бы и так. На практике у этого слияния почти не бывает больше одного голоса: во всём корпусе из 3603 определений всего 40 вхождений `nomipmap`.
    let no_mipmap_by_texture = texture_no_mipmap_flags(&prepared.draws, prepared.textures.len());
    // Замер на `h_house`: 34 из 121 текстур пула НЕ сэмплирует ни один `PreparedDraw`, только собственная отдельная загрузка `crate::level::skin_pass::SkinPass` по `(вид, кусок)`, так что построение полной GPU-текстуры с mip-цепочкой и двух bind group для них здесь было второй, никогда не сэмплируемой резидентностью тех же байтов — ~62.1 МБ на одной этой карте. Эти индексы всё равно нуждаются в слоте (`self.textures[stage.texture]` в `draw_one` индексирует этот `Vec` параллельно `prepared.textures`), но слот, который не будет искать ни один draw, ничего не стоит заполнить крошечной шахматкой-заглушкой вместо настоящих (возможно, больших, возможно, с mip-цепочкой) декодированных байтов.
    let sampled_by_draws = texture_indices_sampled_by_draws(&prepared.draws);
    prepared
        .textures
        .iter()
        .enumerate()
        .map(|(index, texture)| {
            if sampled_by_draws.contains(&index) {
                TextureSlot {
                    source: Some(Arc::clone(texture)),
                    no_mipmap: no_mipmap_by_texture[index],
                }
            } else {
                TextureSlot {
                    source: None,
                    no_mipmap: true,
                }
            }
        })
        .collect()
}

/// Текстура видеокарты для ячейки `slot` (номер `index` в пуле).
#[allow(clippy::too_many_arguments)]
pub(super) fn create_slot_texture(
    frame: &GpuFrame<'_>,
    prepared: &PreparedLevel,
    index: usize,
    slot: &TextureSlot,
    samplers: &LevelSamplers,
    layouts: &Layouts,
    limits: &wgpu::Limits,
    lightmap_binding: Option<&LightmapBinding<'_>>,
) -> Result<GpuTexture, GpuError> {
    let placeholder;
    let (key, texture) = match &slot.source {
        Some(texture) => (&*prepared.texture_keys[index], &**texture),
        None => {
            placeholder = DecodedTexture::checkerboard();
            ("__kdr_character_only__", &placeholder)
        }
    };
    create_texture(
        frame.device,
        frame.queue,
        key,
        texture,
        slot.source.as_ref(),
        slot.no_mipmap,
        &samplers.repeat,
        &samplers.clamp,
        &layouts.texture,
        limits,
        lightmap_binding,
    )
}

/// Всё, что нужно финальному проходу показа цветовой цели.
struct BlitResources {
    shader: Arc<wgpu::ShaderModule>,
    bind_group_layout: Arc<wgpu::BindGroupLayout>,
    pipeline_layout: Arc<wgpu::PipelineLayout>,
    pipeline: Arc<wgpu::RenderPipeline>,
    uniform: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

fn create_blit_resources(
    frame: &GpuFrame<'_>,
    color: &ColorTarget,
    color_sampler: &wgpu::Sampler,
) -> BlitResources {
    let shader = shared(frame.device, "level:shader:present_blit", || {
        frame
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("level present blit"),
                source: wgpu::ShaderSource::Wgsl(include_str!("../present_blit.wgsl").into()),
            })
    });
    let bind_group_layout = shared(frame.device, "level:layout:blit", || {
        frame
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("level present blit layout"),
                entries: &[
                    texture_entry(0),
                    sampler_entry(1),
                    uniform_entry(2, wgpu::ShaderStages::FRAGMENT),
                ],
            })
    });
    let pipeline_layout = shared(frame.device, "level:pipeline_layout:blit", || {
        frame
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("level present blit"),
                bind_group_layouts: &[Some(&bind_group_layout)],
                immediate_size: 0,
            })
    });
    let pipeline = create_blit_pipeline(frame.device, frame.format, &shader, &pipeline_layout);
    let uniform = frame
        .device
        .create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("level present blit uniform"),
            contents: bytemuck::bytes_of(&BlitUniform::zeroed()),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
    let bind_group = create_blit_bind_group(
        frame.device,
        &color.view,
        color_sampler,
        &uniform,
        &bind_group_layout,
    );
    BlitResources {
        shader,
        bind_group_layout,
        pipeline_layout,
        pipeline,
        uniform,
        bind_group,
    }
}

// Строится, только когда уровень действительно расставил ореолы И его материал разрешился: уровень, у которого нет таблицы эффектов или текстуры спрайта, рисуется как раньше, без него.
/// Проход ореолов (строится, только когда уровень их расставил).
pub(super) fn create_halo_pass(
    frame: &GpuFrame<'_>,
    prepared: &PreparedLevel,
    camera_layout: &wgpu::BindGroupLayout,
    occlusion: impl FnOnce() -> WorldTrace,
) -> Option<HaloPass> {
    match (prepared.halos.is_empty(), prepared.halo_material.as_ref()) {
        (false, Some(material)) => {
            preload_shared_texture(
                frame.device,
                frame.queue,
                "halo sprite",
                &material.texture,
                false,
            );
            Some(HaloPass::create(
                frame.device,
                frame.queue,
                HaloPassSetup {
                    camera_layout,
                    color_format: LEVEL_COLOR_FORMAT,
                    depth_format: wgpu::TextureFormat::Depth32Float,
                    texture: &material.texture,
                    blend: blend_state(pipeline_blend(material.blend)),
                },
                prepared.halos.to_vec(),
                occlusion(),
            ))
        }
        _ => None,
    }
}

// То же правило, что у ореолов: строится, только когда уровень расставил системы И их материалы разрешились. Смешивание каждого материала идёт через общий `blend_state`, так что `blendfunc` материала частиц читается ровно так же, как у стадии уровня.
/// Проход частиц расставленных систем.
pub(super) fn create_particle_pass(
    frame: &GpuFrame<'_>,
    prepared: &PreparedLevel,
    camera_layout: &wgpu::BindGroupLayout,
) -> Option<ParticlePass> {
    (!prepared.particles.is_empty()).then(|| {
        for material in prepared.particle_materials.iter() {
            preload_shared_texture(
                frame.device,
                frame.queue,
                &material.name,
                &material.texture,
                true,
            );
        }
        let materials: Vec<ParticleMaterialSetup<'_>> = prepared
            .particle_materials
            .iter()
            .map(|material| ParticleMaterialSetup {
                name: &material.name,
                texture: &material.texture,
                blend: blend_state(pipeline_blend(material.blend)),
                alpha_test: material.alpha_test,
                stage: &material.stage,
            })
            .collect();
        ParticlePass::create(
            frame.device,
            frame.queue,
            ParticlePassSetup {
                camera_layout,
                color_format: LEVEL_COLOR_FORMAT,
                depth_format: wgpu::TextureFormat::Depth32Float,
                materials: &materials,
                // Буферы расставленных систем остаются ровно такими же статичными, как были.
                dynamic_reserve: 0,
            },
            prepared
                .particles
                .iter()
                .map(|placed| ParticleSimulation {
                    system: placed.system.clone(),
                    material: placed.material,
                })
                .collect(),
        )
    })
}

// Второй партикль-проход, у которого НЕТ ни одной своей системы — только зарезервированный пул под событийные эффекты. Отдельный проход, а не расширение предыдущего: у того состав материалов диктует карта, а этот обязан уметь нарисовать любой материал таблицы, даже когда карта не разместила ни одного партикля (в шипнутом корпусе это 21 карта из 32).
/// Проход под событийные эффекты.
pub(super) fn create_event_particle_pass(
    frame: &GpuFrame<'_>,
    prepared: &PreparedLevel,
    camera_layout: &wgpu::BindGroupLayout,
) -> Option<ParticlePass> {
    (!prepared.event_particle_materials.is_empty()).then(|| {
        for material in prepared.event_particle_materials.iter() {
            preload_shared_texture(
                frame.device,
                frame.queue,
                &material.name,
                &material.texture,
                true,
            );
        }
        let materials: Vec<ParticleMaterialSetup<'_>> = prepared
            .event_particle_materials
            .iter()
            .map(|material| ParticleMaterialSetup {
                name: &material.name,
                texture: &material.texture,
                blend: blend_state(pipeline_blend(material.blend)),
                alpha_test: material.alpha_test,
                stage: &material.stage,
            })
            .collect();
        ParticlePass::create(
            frame.device,
            frame.queue,
            ParticlePassSetup {
                camera_layout,
                color_format: LEVEL_COLOR_FORMAT,
                depth_format: wgpu::TextureFormat::Depth32Float,
                materials: &materials,
                dynamic_reserve: EVENT_SPRITE_RESERVE,
            },
            Vec::new(),
        )
    })
}

// То же правило, что у ореолов/частиц: строится, только когда уровень действительно расставил население. Список материалов каждого вида параллелен кускам его собственной сетки, а `kind`/`clip_pool` каждого персонажа проверены на диапазон/непустоту — всё это проверяет `PreparedLevel::validate` до создания `GpuLevel`. Дедупликацию на уровне вида (один конвейер/bind group/индексный буфер на вид, а не на тело) делает сам `SkinPass::create`.
/// Проход персонажей.
pub(super) fn create_character_pass(
    frame: &GpuFrame<'_>,
    prepared: &PreparedLevel,
    camera_layout: &wgpu::BindGroupLayout,
    previous: Option<SkinPass>,
) -> Option<SkinPass> {
    (!prepared.characters.is_empty()).then(|| {
        // Текстуры тел: уже залитые пулом уровня берутся из кеша, остальные заливаются здесь ОДИН раз на текстуру (общие для видов и карт), а не по разу на пару `(вид, кусок)`;
        let wanted: std::collections::BTreeSet<usize> = prepared
            .character_kinds
            .iter()
            .flat_map(|kind| kind.materials.iter().map(|material| material.texture))
            .collect();
        // Серийно: заливка из нескольких потоков упирается в замки wgpu и выходит медленнее (замер).
        for index in wanted {
            preload_shared_texture(
                frame.device,
                frame.queue,
                &prepared.texture_keys[index],
                &prepared.textures[index],
                false,
            );
        }
        let kinds: Vec<SkinKindSetup<'_>> = prepared
            .character_kinds
            .iter()
            .map(|kind| {
                let materials: Vec<SkinMaterialSetup<'_>> = kind
                    .mesh
                    .pieces()
                    .iter()
                    .zip(kind.materials.iter())
                    .map(|(piece, material)| SkinMaterialSetup {
                        name: &piece.material,
                        texture: &prepared.textures[material.texture],
                        blend: material.blend,
                        alpha_test: material.alpha_test,
                    })
                    .collect();
                SkinKindSetup {
                    mesh: Arc::clone(&kind.mesh),
                    materials,
                }
            })
            .collect();
        let instances: Vec<IdleInstanceSetup> = prepared
            .characters
            .iter()
            .map(|character| IdleInstanceSetup {
                base: SkinInstanceSetup {
                    kind: character.kind,
                    clip_pool: Arc::clone(&character.clip_pool),
                    position: character.position,
                    facing_degrees: character.facing_degrees,
                    rng_seed: character.rng_seed,
                },
                lazy_pool: Arc::clone(&character.lazy_clip_pool),
                walk_pool: Arc::clone(&character.walk_clip_pool),
                run_pool: Arc::clone(&character.run_clip_pool),
                turn_pool: Arc::clone(&character.turn_clip_pool),
                shoot_pool: Arc::clone(&character.shoot_clip_pool),
                shoot_recoil_pool: Arc::clone(&character.shoot_recoil_clip_pool),
                hurt_pool: Arc::clone(&character.hurt_clip_pool),
                fall_pool: Arc::clone(&character.fall_clip_pool),
                death_pool: Arc::clone(&character.death_clip_pool),
                held_kind: character.held_kind,
            })
            .collect();
        SkinPass::create_with_idle_pools_reusing(
            frame.device,
            frame.queue,
            SkinPassSetup {
                camera_layout,
                color_format: LEVEL_COLOR_FORMAT,
                depth_format: wgpu::TextureFormat::Depth32Float,
            },
            kinds,
            instances,
            previous,
        )
    })
}

// То же правило, что у ореолов/частиц/самого прохода персонажей: строится, только когда уровень расставил население И разрешился материал тени. `ground_positions` — собственное размещение каждого персонажа (`PlacedCharacterInstance::position`, уже установлено как высота ног владельца в мире — док модуля `skin_pass.rs`), в ТОМ ЖЕ порядке, которым `character_pass` выше индексирует экземпляры, поскольку `ShadowPass::update` читает деформированные вершины обратно из того же [`SkinPass`] по индексу (док `Self::update` в `level/shadow_pass.rs`).
/// Проход теней персонажей.
pub(super) fn create_shadow_pass(
    frame: &GpuFrame<'_>,
    prepared: &PreparedLevel,
    camera_layout: &wgpu::BindGroupLayout,
) -> Option<ShadowPass> {
    // `system.video.shadowquality` читается при создании (как у конструкторов теней оригинала, `sub_4516E0`): `0` — теней нет, иначе сторона силуэта `1 << качество` ([`silhouette_edge_for_quality`]).
    let edge = silhouette_edge_for_quality(crate::core::config::registry_int(
        "system.video.shadowquality",
    ))?;
    match (
        prepared.characters.is_empty(),
        prepared.shadow_material.as_ref(),
    ) {
        (false, Some(material)) => {
            // Качество `1` — `SimpleShadow` (`sub_4516E0`): шипнутое пятно вместо силуэта. Слои — квадрат со стороной текстуры; нет текстуры или она не квадрат — прежний грубый силуэт ([`silhouette_edge_for_quality`]).
            let simple = (crate::core::config::registry_int("system.video.shadowquality") == 1)
                .then(|| material.simple_texture.as_ref())
                .flatten()
                .filter(|texture| texture.width == texture.height && texture.width > 0);
            let mut pass = ShadowPass::create_with_edge(
                frame.device,
                frame.queue,
                ShadowPassSetup {
                    camera_layout,
                    color_format: LEVEL_COLOR_FORMAT,
                    depth_format: wgpu::TextureFormat::Depth32Float,
                    blend: blend_state(pipeline_blend(material.blend)),
                },
                prepared
                    .characters
                    .iter()
                    .map(|character| character.position)
                    .collect(),
                material.shadow_rate,
                simple.map_or(edge, |texture| texture.width),
            );
            if let Some(texture) = simple {
                pass.set_simple_texture(frame.queue, &texture.rgba);
            }
            Some(pass)
        }
        _ => None,
    }
}

// Строится, когда разрешился материал ХОТЯ БЫ ОДНОГО из четырёх слоёв: слой, чей материал остался `None` (нет определения шейдера, недекодируемая текстура), просто ничего не получает от [`GridPass::draw`] — та же терпимая контрактом схема по слоям, что у любого другого необязательного прохода этого рендерера для уровня в целом.
/// Проход сетки.
pub(super) fn create_grid_pass(
    frame: &GpuFrame<'_>,
    prepared: &PreparedLevel,
    camera_layout: &wgpu::BindGroupLayout,
) -> Option<GridPass> {
    (!prepared.grid_materials.is_empty()).then(|| {
        let mut layers: [Option<GridLayerSetup<'_>>; 5] = [None, None, None, None, None];
        for (slot, (material, name)) in prepared.grid_materials.slots().into_iter().enumerate() {
            layers[slot] = grid_layer_setup(material, name);
        }
        // Пятый слот — `purewhite`, материал из shaders.shader, четырёхслойному соответствию `slots()` не принадлежит.
        layers[SLOT_CONTOUR] = grid_layer_setup(&prepared.grid_materials.contour, "purewhite");
        GridPass::create(
            frame.device,
            frame.queue,
            GridPassSetup {
                camera_layout,
                color_format: LEVEL_COLOR_FORMAT,
                depth_format: wgpu::TextureFormat::Depth32Float,
                layers,
            },
        )
    })
}
