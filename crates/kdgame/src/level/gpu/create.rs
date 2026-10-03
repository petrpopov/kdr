//! Создание `GpuLevel` на устройстве wgpu: `GpuLevel::create`.

use super::*;

impl GpuLevel {
    pub fn create(frame: &GpuFrame<'_>, prepared: &PreparedLevel) -> Result<Self, GpuError> {
        let limits = frame.device.limits();
        validate_gpu_requirements(prepared, frame.width, frame.height, &limits)?;
        let lightmapped = prepared.lightmap.is_some();
        let layouts = Layouts::new(frame.device, lightmapped);
        let texture_shader = create_shader_module(frame.device, "base_texture.wgsl");
        let folded_lightmap_shader =
            lightmapped.then(|| create_shader_module(frame.device, "lightmap.wgsl"));
        let stage_lightmap_shader =
            lightmapped.then(|| create_shader_module(frame.device, "stage_lightmap.wgsl"));
        // Compiled unconditionally: a `tcGen reflection` material is not gated on the level having
        // a lightmap atlas (Task 6/§5).
        let reflection_shader = create_shader_module(frame.device, "reflection.wgsl");
        let pipeline_layout = create_pipeline_layout(frame.device, &layouts);
        let shaders = Shaders {
            texture: &texture_shader,
            folded_lightmap: folded_lightmap_shader.as_ref(),
            stage_lightmap: stage_lightmap_shader.as_ref(),
            reflection: &reflection_shader,
        };
        let keys: Vec<PipelineKey> = prepared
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
            .collect();
        let pipelines = build_pipelines(frame.device, &pipeline_layout, &shaders, keys);
        let depth = create_depth(frame.device, frame.width, frame.height, &limits)?;
        let color = create_color_target(frame.device, frame.width, frame.height, &limits)?;
        let color_sampler = frame.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("level present sampler"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        // Item 2: trilinear (linear mag/min, linear between mip levels) -- unlike the
        // pre-M2.7 point-sampled default, this now actually matters once a base texture can carry
        // more than one mip level. Nothing here gates on whether THIS PARTICULAR level's textures
        // ended up with more than one level; a single-level texture (`nomipmap`, or a base with no
        // mips at all) samples its one level identically whether the descriptor says
        // `mipmap_filter: Linear` or not, so one sampler pair covers both cases.
        let sampler = frame.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("level repeat sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        // Design doc §4: the same texture, addressed with the clamp-to-edge sampler instead of
        // repeat, for `clampmap` stages -- a bind-group choice, not a pipeline permutation.
        let clamp_sampler = frame.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("level clamp sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        // The atlas is one packed sheet of per-surface patches, so it must clamp rather than
        // repeat (a wrapped sample would bleed in an unrelated patch) and filter linearly, since
        // its texels are far larger on screen than a base texture's.
        let lightmap_sampler = frame.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("level lightmap sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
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
            sampler: &lightmap_sampler,
        });
        // Item 2: per-texture `nomipmap` resolution, merged across every stage of every draw
        // that samples it. "Any consumer says `nomipmap`" wins over "some other consumer of the
        // same texture doesn't": generating a mip chain the original wouldn't have built is a
        // bigger deviation than declining to generate one an ordinary user of the same texture
        // would have been happy to receive anyway. In practice this merge almost never has more
        // than one voter -- `SHADER-CORPUS-CENSUS.md` counts only 40 `nomipmap` occurrences across
        // the whole 3603-definition corpus.
        let no_mipmap_by_texture =
            texture_no_mipmap_flags(&prepared.draws, prepared.textures.len());
        // Review (`oracle/KNOWN_DIVERGENCES.md`'s M4.6 entry previously claimed a character
        // texture is "never uploaded twice either" -- measured false on `h_house`: 34 of its 121
        // pooled textures are sampled by NO `PreparedDraw` at all, only by
        // `crate::level::skin_pass::SkinPass`'s own separate per-`(kind, piece)` upload, so building
        // a full mip-chained GPU texture and two bind groups for them here was a second, never-
        // sampled residency of the same bytes -- ~62.1 MB of it on that one map). Those indices
        // still need a slot (`self.textures[stage.texture]` in `draw_one` indexes this `Vec`
        // parallel to `prepared.textures`), but a slot no draw will ever look up costs nothing to
        // fill with the tiny checkerboard placeholder instead of the real (possibly large,
        // possibly mip-chained) decoded bytes.
        let sampled_by_draws = texture_indices_sampled_by_draws(&prepared.draws);
        let placeholder = DecodedTexture::checkerboard();
        let textures = prepared
            .textures
            .iter()
            .enumerate()
            .map(|(index, texture)| {
                let (key, texture, no_mipmap) = if sampled_by_draws.contains(&index) {
                    (
                        &*prepared.texture_keys[index],
                        texture,
                        no_mipmap_by_texture[index],
                    )
                } else {
                    ("__kdr_character_only__", &placeholder, true)
                };
                create_texture(
                    frame.device,
                    frame.queue,
                    key,
                    texture,
                    no_mipmap,
                    &sampler,
                    &clamp_sampler,
                    &layouts.texture,
                    &limits,
                    lightmap_binding.as_ref(),
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        let camera_buffer = frame
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("level camera"),
                contents: bytemuck::bytes_of(&CameraUniform::zeroed()),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            });
        let camera_bind_group = frame.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("level camera"),
            layout: &layouts.camera,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: camera_buffer.as_entire_binding(),
            }],
        });
        let draws = prepared
            .draws
            .iter()
            .map(|draw| create_draw(frame.device, draw, &layouts.draw, &limits, lightmapped))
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
        let blit_shader = frame
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("level present blit"),
                source: wgpu::ShaderSource::Wgsl(include_str!("../present_blit.wgsl").into()),
            });
        let blit_bind_group_layout =
            frame
                .device
                .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("level present blit layout"),
                    entries: &[
                        texture_entry(0),
                        sampler_entry(1),
                        uniform_entry(2, wgpu::ShaderStages::FRAGMENT),
                    ],
                });
        let blit_pipeline_layout =
            frame
                .device
                .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("level present blit"),
                    bind_group_layouts: &[&blit_bind_group_layout],
                    push_constant_ranges: &[],
                });
        let blit_pipeline = create_blit_pipeline(
            frame.device,
            frame.format,
            &blit_shader,
            &blit_pipeline_layout,
        );
        let blit_uniform = frame
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("level present blit uniform"),
                contents: bytemuck::bytes_of(&BlitUniform::zeroed()),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            });
        let blit_bind_group = create_blit_bind_group(
            frame.device,
            &color.view,
            &color_sampler,
            &blit_uniform,
            &blit_bind_group_layout,
        );
        // Built only when the level actually placed halos AND its material resolved: a level whose
        // effect table or sprite texture is missing renders exactly as it did before, without one.
        let halo_pass = match (prepared.halos.is_empty(), prepared.halo_material.as_ref()) {
            (false, Some(material)) => Some(HaloPass::create(
                frame.device,
                frame.queue,
                HaloPassSetup {
                    camera_layout: &layouts.camera,
                    color_format: LEVEL_COLOR_FORMAT,
                    depth_format: wgpu::TextureFormat::Depth32Float,
                    texture: &material.texture,
                    blend: blend_state(pipeline_blend(material.blend)),
                },
                prepared.halos.to_vec(),
                occlusion_geometry(prepared),
            )),
            _ => None,
        };
        // Same rule as halos: built only when the level placed systems AND their materials
        // resolved. The blend of each material goes through the shared `blend_state`, so a
        // particle material's `blendfunc` is read exactly the way a level stage's is.
        let particle_pass = (!prepared.particles.is_empty()).then(|| {
            let materials: Vec<ParticleMaterialSetup<'_>> = prepared
                .particle_materials
                .iter()
                .map(|material| ParticleMaterialSetup {
                    name: &material.name,
                    texture: &material.texture,
                    blend: blend_state(pipeline_blend(material.blend)),
                    alpha_test: material.alpha_test,
                })
                .collect();
            ParticlePass::create(
                frame.device,
                frame.queue,
                ParticlePassSetup {
                    camera_layout: &layouts.camera,
                    color_format: LEVEL_COLOR_FORMAT,
                    depth_format: wgpu::TextureFormat::Depth32Float,
                    materials: &materials,
                    // The placed systems' buffers stay exactly as static as they were.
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
        });
        // Блок D: второй партикль-проход, у которого НЕТ ни одной своей системы — только
        // зарезервированный пул под событийные эффекты. Отдельный проход, а не расширение
        // предыдущего: у того состав материалов диктует карта, а этот обязан уметь нарисовать
        // любой материал таблицы, даже когда карта не разместила ни одного партикля (в шипнутом
        // корпусе это 21 карта из 32).
        let event_particle_pass = (!prepared.event_particle_materials.is_empty()).then(|| {
            let materials: Vec<ParticleMaterialSetup<'_>> = prepared
                .event_particle_materials
                .iter()
                .map(|material| ParticleMaterialSetup {
                    name: &material.name,
                    texture: &material.texture,
                    blend: blend_state(pipeline_blend(material.blend)),
                    alpha_test: material.alpha_test,
                })
                .collect();
            ParticlePass::create(
                frame.device,
                frame.queue,
                ParticlePassSetup {
                    camera_layout: &layouts.camera,
                    color_format: LEVEL_COLOR_FORMAT,
                    depth_format: wgpu::TextureFormat::Depth32Float,
                    materials: &materials,
                    dynamic_reserve: EVENT_SPRITE_RESERVE,
                },
                Vec::new(),
            )
        });
        // Имя материала -> индекс его группы в проходе выше. Менеджер эффектов знает про материал
        // только его имя из колонки 4 `3DEffects.txt`, а проход адресуется индексом.
        let event_material_index: BTreeMap<String, usize> = prepared
            .event_particle_materials
            .iter()
            .enumerate()
            .map(|(index, material)| (material.name.clone(), index))
            .collect();
        // Same rule as halos/particles: built only when the level actually placed a population.
        // Each kind's material list is parallel to its own mesh's pieces, and every character's
        // `kind`/`clip_pool` are validated in range/non-empty -- all checked by
        // `PreparedLevel::validate` before a `GpuLevel` is ever created from it. `SkinPass::create`
        // itself does the kind-level dedup (one pipeline/bind-group/index-buffer per kind, not per
        // body) described in `oracle/KNOWN_DIVERGENCES.md`'s M4.6 entry.
        let character_pass = (!prepared.characters.is_empty()).then(|| {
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
            SkinPass::create_with_idle_pools(
                frame.device,
                frame.queue,
                SkinPassSetup {
                    camera_layout: &layouts.camera,
                    color_format: LEVEL_COLOR_FORMAT,
                    depth_format: wgpu::TextureFormat::Depth32Float,
                },
                kinds,
                instances,
            )
        });
        // Same rule as halos/particles/the character pass itself: built only when the level placed
        // a population AND its shadow material resolved. `ground_positions` is every character's
        // OWN placement (`PlacedCharacterInstance::position`, already established to be exactly the
        // owner's feet height in world space -- `skin_pass.rs`'s own module doc), in the SAME order
        // `character_pass` above indexes its instances, since `ShadowPass::update` reads the
        // deformed vertices back out of that same [`SkinPass`] by index (`level/shadow_pass.rs`'s
        // own doc on `Self::update`).
        let shadow_pass = match (
            prepared.characters.is_empty(),
            prepared.shadow_material.as_ref(),
        ) {
            (false, Some(material)) => Some(ShadowPass::create(
                frame.device,
                frame.queue,
                ShadowPassSetup {
                    camera_layout: &layouts.camera,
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
            )),
            _ => None,
        };
        // Built whenever ANY of the four layers resolved a material -- a layer whose own
        // material stayed `None` (missing shader definition, undecodable texture) simply has
        // nothing [`GridPass::draw`] ever draws for it, the same tolerant per-layer contract every
        // other optional pass in this renderer has for the level as a whole.
        let grid_pass = (!prepared.grid_materials.is_empty()).then(|| {
            let mut layers: [Option<GridLayerSetup<'_>>; 5] = [None, None, None, None, None];
            for (slot, (material, name)) in prepared.grid_materials.slots().into_iter().enumerate()
            {
                layers[slot] = grid_layer_setup(material, name);
            }
            // Пятый слот — `purewhite`, материал из shaders.shader,
            // четырёхслойному соответствию `slots()` не принадлежит.
            layers[SLOT_CONTOUR] = grid_layer_setup(&prepared.grid_materials.contour, "purewhite");
            GridPass::create(
                frame.device,
                frame.queue,
                GridPassSetup {
                    camera_layout: &layouts.camera,
                    color_format: LEVEL_COLOR_FORMAT,
                    depth_format: wgpu::TextureFormat::Depth32Float,
                    layers,
                },
            )
        });
        Ok(Self {
            format: frame.format,
            depth_size: (frame.width, frame.height),
            depth,
            color,
            color_sampler,
            pipelines,
            lightmapped,
            _lightmap: lightmap_texture,
            camera_buffer,
            camera_bind_group,
            draws,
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
            pending_character_action_overrides: Vec::new(),
            pending_character_action_clip_overrides: Vec::new(),
            pending_character_action_restores: Vec::new(),
            pending_character_stance_pools: Vec::new(),
            pending_character_held_kinds: Vec::new(),
            hidden_character: None,
            unseen_characters: std::collections::HashSet::new(),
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
