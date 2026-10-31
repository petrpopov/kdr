//! Пересборка `GpuLevel` по новому снимку уровня с переиспользованием всего, что не изменилось.
//!
//! Скриптовый `spawnz`/`disappear` (`_bus_turn.act` возит трамваи каждый ход), посадка и высадка,
//! выбитая дверь, разрушение и осколки стекла меняют снимок [`PreparedLevel`], и уровень на
//! видеокарте собирается заново. Полная сборка ([`GpuLevel::create`]) компилирует все шейдеры,
//! заливает все текстуры с уменьшенными копиями, строит буферы всей геометрии — рывок в сотни
//! миллисекунд на событие. Меняются же обычно только тела или несколько дроу: всё, что в новом
//! снимке то же самое (по тождеству `Arc` или по содержимому дроу), переходит в новый уровень как
//! есть.
//!
//! Состояние кадра (очереди пушей сцены, оверрайды матриц дроу, интерфейс) сбрасывается так же,
//! как у новой сборки: сцена после пересборки сообщает его заново
//! (`crate::level::scene::GameScene::ensure_gpu`). Исключение — население: если тела не менялись,
//! проход тел переживает пересборку вместе с их позами и очередями пушей, и сцене повторять
//! разовые пуши не нужно ([`GpuLevel::population_rebuilt`]).

use super::*;

impl GpuLevel {
    /// Пересобирает уровень по `prepared`, забирая у `self` всё, что не изменилось: конвейеры,
    /// текстуры, буферы дроу, атлас, проходы ореолов, частиц, сетки и интерфейса, а при тех же
    /// телах — и проход населения с тенями. Другое устройство, другой атлас лайтмапов или другие
    /// габариты уровня — полная сборка ([`Self::create`]).
    ///
    /// # Errors
    /// Те же, что у [`Self::create`].
    pub fn rebuild(self, frame: &GpuFrame<'_>, prepared: &PreparedLevel) -> Result<Self, GpuError> {
        let lightmapped = prepared.lightmap.is_some();
        if self.device_id != *frame.device
            || self.lightmapped != lightmapped
            || !same_optional_arc(self.prepared_lightmap.as_ref(), prepared.lightmap.as_ref())
            || self.prepared_bounds != prepared.bounds
        {
            return Self::create(frame, prepared);
        }
        let limits = frame.device.limits();
        self.validate_rebuild(frame, prepared, &limits)?;
        let Self {
            format,
            depth_size,
            render_scale,
            world_resolution,
            depth,
            color,
            samplers,
            device_id,
            layouts,
            lightmap_view,
            prepared_lightmap,
            texture_slots: old_slots,
            prepared_halo_material,
            prepared_particle_materials,
            prepared_event_particle_materials,
            population_stale,
            pipelines: old_pipelines,
            _lightmap,
            camera_buffer,
            camera_bind_group,
            draws: old_draws,
            mut stage_uniforms,
            textures: old_textures,
            blit_shader,
            blit_bind_group_layout,
            blit_pipeline_layout,
            blit_pipeline,
            blit_uniform,
            blit_bind_group,
            mut stats,
            prepared_draws: old_prepared_draws,
            // Держится до конца пересборки: адреса текстур старых видов тел сравниваются с новыми ([`SkinPass::create_with_idle_pools_reusing`]), и старая текстура не должна освободиться раньше.
            prepared_textures: _old_prepared_textures,
            debug_lightmap,
            halo_pass,
            prepared_halos,
            particle_pass,
            prepared_particles,
            event_particle_pass,
            event_material_index,
            modern_fx,
            character_pass,
            prepared_character_kinds,
            prepared_characters,
            shadow_pass,
            prepared_shadow_material,
            grid_pass,
            prepared_grid_materials,
            ui_pass,
            pending_character_overrides,
            pending_character_action_overrides,
            pending_character_action_clip_overrides,
            pending_character_action_restores,
            pending_character_stance_pools,
            pending_character_held_kinds,
            pending_character_kinds,
            hidden_character,
            unseen_characters,
            unthrottled_characters,
            draw_model_overrides: old_overrides,
            view_culling,
            ..
        } = self;

        // Конвейеры: старые с ключами, которые ещё нужны, плюс недостающие (шейдеры компилируются, только если чего-то не хватает).
        let keys = level_pipeline_keys(prepared, lightmapped);
        let wanted: std::collections::HashSet<PipelineKey> = keys.into_iter().collect();
        let mut pipelines = old_pipelines;
        pipelines.retain(|key, _| wanted.contains(key));
        let missing: Vec<PipelineKey> = wanted
            .iter()
            .filter(|key| !pipelines.contains_key(key))
            .copied()
            .collect();
        if !missing.is_empty() {
            pipelines.extend(compile_level_pipelines(
                frame.device,
                &layouts,
                lightmapped,
                missing,
            ));
            stats.pipeline_generation = stats.pipeline_generation.saturating_add(1);
        }

        // Пул текстур: ячейка, где лежит та же текстура с тем же `nomipmap`, остаётся на видеокарте.
        let lightmap_binding = lightmap_view.as_ref().map(|view| LightmapBinding {
            view,
            sampler: &samplers.lightmap,
        });
        let texture_slots = pool_texture_slots(prepared);
        let mut old_textures: Vec<Option<GpuTexture>> =
            old_textures.into_iter().map(Some).collect();
        let mut textures = Vec::with_capacity(texture_slots.len());
        let mut slot_kept = Vec::with_capacity(texture_slots.len());
        for (index, slot) in texture_slots.iter().enumerate() {
            let kept = old_slots
                .get(index)
                .filter(|old| old.same_as(slot))
                .and_then(|_| old_textures.get_mut(index).and_then(Option::take));
            slot_kept.push(kept.is_some());
            match kept {
                Some(texture) => textures.push(texture),
                None => textures.push(create_slot_texture(
                    frame,
                    prepared,
                    index,
                    slot,
                    &samplers,
                    &layouts,
                    &limits,
                    lightmap_binding.as_ref(),
                )?),
            }
        }
        if slot_kept.iter().any(|kept| !kept) {
            stats.textures_generation = stats.textures_generation.saturating_add(1);
        }

        // Дроу: тот же снимок или та же геометрия на тех же текстурах — буферы остаются. У оставленного дроу, чья матрица изменилась (истёкший осколок) или была переопределена сценой, uniform переписывается тем, что записала бы новая сборка.
        let draws_same = Arc::ptr_eq(&old_prepared_draws, &prepared.draws);
        let mut old_draws: Vec<Option<GpuDraw>> = old_draws.into_iter().map(Some).collect();
        let mut draws = Vec::with_capacity(prepared.draws.len());
        let mut created_draw = false;
        for (index, draw) in prepared.draws.iter().enumerate() {
            let previous = old_prepared_draws.get(index);
            let reusable = previous.is_some_and(|previous| {
                (draws_same || same_draw_geometry(previous, draw))
                    && draw_textures_kept(draw, &slot_kept)
            });
            let kept = if reusable {
                old_draws.get_mut(index).and_then(Option::take)
            } else {
                None
            };
            match kept {
                Some(gpu_draw) => {
                    let model_changed =
                        previous.is_some_and(|previous| previous.model != draw.model);
                    if model_changed || old_overrides.contains_key(&index) {
                        rewrite_creation_uniforms(&mut stage_uniforms, &gpu_draw, draw);
                    }
                    draws.push(gpu_draw);
                }
                None => {
                    created_draw = true;
                    let pair = PairSources {
                        layout: &layouts.pair,
                        textures: &textures,
                        repeat: &samplers.repeat,
                        clamp: &samplers.clamp,
                        lightmap: lightmap_binding.as_ref(),
                    };
                    draws.push(create_draw(
                        frame.device,
                        draw,
                        &layouts.draw,
                        &pair,
                        &limits,
                        lightmapped,
                        &mut stage_uniforms,
                    )?);
                }
            }
        }
        if created_draw || draws.len() != old_draws.len() {
            stats.buffers_generation = stats.buffers_generation.saturating_add(1);
        }
        let ground_floor = prepared
            .draws
            .iter()
            .filter_map(|draw| match draw.floor {
                Floor::Numbered(number) => Some(number),
                Floor::Unassigned | Floor::Sky => None,
            })
            .min();

        // Ореолы закрываются геометрией уровня (тест окклюзии), поэтому при другом снимке дроу проход строится заново.
        let halo_pass = if draws_same
            && Arc::ptr_eq(&prepared_halos, &prepared.halos)
            && same_optional_arc(
                prepared_halo_material.as_ref(),
                prepared.halo_material.as_ref(),
            ) {
            halo_pass
        } else {
            create_halo_pass(frame, prepared, &layouts.camera, || {
                occlusion_geometry(prepared)
            })
        };
        let particle_pass = if Arc::ptr_eq(&prepared_particles, &prepared.particles)
            && Arc::ptr_eq(&prepared_particle_materials, &prepared.particle_materials)
        {
            particle_pass
        } else {
            create_particle_pass(frame, prepared, &layouts.camera)
        };
        // YOLO-проход строится по тем же событийным материалам: пока они те же, он переживает пересборку (его пересоздание — десятки буферов частиц и рывок кадра на каждый ход ИИ). Устройство то же (иначе была бы полная сборка), глубина и слои камеры тоже перешли как есть.
        let events_same = Arc::ptr_eq(
            &prepared_event_particle_materials,
            &prepared.event_particle_materials,
        );
        let modern_fx = if events_same { modern_fx } else { None };
        let (event_particle_pass, event_material_index) = if events_same {
            (event_particle_pass, event_material_index)
        } else {
            (
                create_event_particle_pass(frame, prepared, &layouts.camera),
                prepared
                    .event_particle_materials
                    .iter()
                    .enumerate()
                    .map(|(index, material)| (material.name.clone(), index))
                    .collect(),
            )
        };
        let grid_pass = if Arc::ptr_eq(&prepared_grid_materials, &prepared.grid_materials) {
            grid_pass
        } else {
            create_grid_pass(frame, prepared, &layouts.camera)
        };

        // Население: строится заново, только если изменился слепок тел или видов (или сцена попросила, [`Self::mark_population_stale`]); тогда виды, не изменившиеся по содержимому, переходят в новый проход без повторной заливки.
        let population_fresh = population_stale
            || !Arc::ptr_eq(&prepared_characters, &prepared.characters)
            || !Arc::ptr_eq(&prepared_character_kinds, &prepared.character_kinds);
        let (character_pass, shadow_pass) = if population_fresh {
            let character_pass =
                create_character_pass(frame, prepared, &layouts.camera, character_pass);
            (
                character_pass,
                create_shadow_pass(frame, prepared, &layouts.camera),
            )
        } else if !same_shadow_material(
            prepared_shadow_material.as_ref(),
            prepared.shadow_material.as_ref(),
        ) {
            (
                character_pass,
                create_shadow_pass(frame, prepared, &layouts.camera),
            )
        } else {
            (character_pass, shadow_pass)
        };
        // Интерфейс строится под формат кадра; при той же поверхности его атласы остаются.
        let ui_pass = ui_pass.filter(|_| format == frame.format);
        stats.live_pipelines = pipelines.len() as u64;

        // Очереди пушей тел живут вместе с проходом: переиспользованный проход сохраняет их, новый начинает с пустых, как при полной сборке.
        let kept = !population_fresh;
        Ok(Self {
            format,
            depth_size,
            render_scale,
            world_resolution,
            depth,
            color,
            samplers,
            device_id,
            layouts,
            lightmap_view,
            prepared_lightmap,
            texture_slots,
            prepared_halo_material: prepared.halo_material.clone(),
            prepared_particle_materials: Arc::clone(&prepared.particle_materials),
            prepared_event_particle_materials: Arc::clone(&prepared.event_particle_materials),
            full_build: false,
            population_fresh,
            population_stale: false,
            pipelines,
            lightmapped,
            _lightmap,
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
            stats,
            prepared_draws: Arc::clone(&prepared.draws),
            prepared_textures: Arc::clone(&prepared.textures),
            prepared_texture_keys: Arc::clone(&prepared.texture_keys),
            prepared_bounds: prepared.bounds,
            debug_lightmap,
            halo_pass,
            prepared_halos: Arc::clone(&prepared.halos),
            particle_pass,
            prepared_particles: Arc::clone(&prepared.particles),
            event_particle_pass,
            event_material_index,
            modern_fx,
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
            ui_pass,
            pending_ui: crate::level::ui::UiFrame::default(),
            pending_curtain: false,
            pending_character_overrides: kept_or_empty(kept, pending_character_overrides),
            pending_draw_model_overrides: Vec::new(),
            pending_scattered_items: None,
            draw_model_overrides: BTreeMap::new(),
            view_culling,
            draw_counters: std::cell::Cell::new(DrawCounters::default()),
            pending_character_action_overrides: kept_or_empty(
                kept,
                pending_character_action_overrides,
            ),
            pending_character_action_clip_overrides: kept_or_empty(
                kept,
                pending_character_action_clip_overrides,
            ),
            pending_character_action_restores: kept_or_empty(
                kept,
                pending_character_action_restores,
            ),
            pending_character_stance_pools: kept_or_empty(kept, pending_character_stance_pools),
            pending_character_held_kinds: kept_or_empty(kept, pending_character_held_kinds),
            pending_character_kinds: kept_or_empty(kept, pending_character_kinds),
            hidden_character: hidden_character.filter(|_| kept),
            unseen_characters: if kept {
                unseen_characters
            } else {
                std::collections::HashSet::new()
            },
            unthrottled_characters: kept_or_empty(kept, unthrottled_characters),
        })
    }

    /// Проверки пересборки. Тот же снимок дроу уже проверен при прошлой сборке, поэтому смотрится только изменившееся: тела, частицы и новые текстуры; другой снимок дроу — полная проверка, как у [`Self::create`].
    fn validate_rebuild(
        &self,
        frame: &GpuFrame<'_>,
        prepared: &PreparedLevel,
        limits: &wgpu::Limits,
    ) -> Result<(), GpuError> {
        if !Arc::ptr_eq(&self.prepared_draws, &prepared.draws) {
            return validate_gpu_requirements(prepared, frame.width, frame.height, limits);
        }
        validate_target_limits(frame.width, frame.height, limits)?;
        prepared.validate_population()?;
        prepared.validate_particles()?;
        for (index, (key, texture)) in prepared
            .texture_keys
            .iter()
            .zip(prepared.textures.iter())
            .enumerate()
        {
            let known = self
                .prepared_textures
                .get(index)
                .is_some_and(|old| Arc::ptr_eq(old, texture));
            if !known {
                validate_texture(key, texture)?;
                validate_texture_for_limits(key, texture, limits)?;
            }
        }
        Ok(())
    }

    /// Собран ли уровень целиком ([`Self::create`]), а не пересобран из прежнего ([`Self::rebuild`]).
    #[must_use]
    pub fn was_full_build(&self) -> bool {
        self.full_build
    }

    /// Построено ли население заново этой сборкой — тогда тела стоят по слепку [`PreparedLevel::characters`], и сцене нужно повторить им разовые пуши (место, строка клипов, предмет, облик, движение). `false` — проход тел пережил пересборку вместе с их состоянием.
    #[must_use]
    pub fn population_rebuilt(&self) -> bool {
        self.population_fresh
    }

    /// Следующая [`Self::rebuild`] обязана построить население заново, даже если слепок тел тот же: сцена изменила то, что тела получают только разовыми пушами (загрузка сейва раздаёт стойки и предметы из файла).
    pub fn mark_population_stale(&mut self) {
        self.population_stale = true;
    }
}

/// Очередь `queue`, если проход, которому она адресована, пережил пересборку; иначе пустая, как у новой сборки.
fn kept_or_empty<T>(kept: bool, queue: Vec<T>) -> Vec<T> {
    if kept {
        queue
    } else {
        Vec::new()
    }
}

/// Одна ли аллокация у двух необязательных `Arc` (оба `None` — тоже да).
fn same_optional_arc<T>(a: Option<&Arc<T>>, b: Option<&Arc<T>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    }
}

/// Даёт ли `b` те же буферы и bind group, что `a`: всё, из чего [`create_draw`] строит ресурсы, кроме матрицы (её несёт uniform, он переписывается отдельно).
fn same_draw_geometry(a: &PreparedDraw, b: &PreparedDraw) -> bool {
    a.indices == b.indices
        && a.texture == b.texture
        && a.floor == b.floor
        && a.folds_lightmap == b.folds_lightmap
        && a.polarity == b.polarity
        && a.state == b.state
        && a.stages == b.stages
        && bytemuck::cast_slice::<GpuVertex, u8>(&a.vertices)
            == bytemuck::cast_slice::<GpuVertex, u8>(&b.vertices)
}

/// Все ли текстуры, которые держит bind group прохода двух текстур этого дроу, остались на видеокарте. Остальные стадии берут группу текстуры по номеру каждый кадр, им пересоздание пула не мешает, но проверяются так же — проще и строже.
fn draw_textures_kept(draw: &PreparedDraw, kept: &[bool]) -> bool {
    let kept_at = |index: usize| kept.get(index).copied().unwrap_or(false);
    kept_at(draw.texture)
        && draw.stages.iter().all(|stage| {
            let base = match stage.source {
                StageSource::Texture(index) => kept_at(index),
                StageSource::Lightmap => true,
            };
            let second = match stage.second.as_ref().map(|second| &second.source) {
                Some(StageSource::Texture(index)) => kept_at(*index),
                _ => true,
            };
            base && second
        })
}

/// Uniform каждой стадии дроу — ровно то, что записал бы [`create_draw`].
fn rewrite_creation_uniforms(
    uniforms: &mut StageUniforms,
    gpu_draw: &GpuDraw,
    draw: &PreparedDraw,
) {
    let lightmap_enable = if !draw.folds_lightmap || draw.state.lightmapped {
        1.0
    } else {
        0.0
    };
    for (gpu_stage, stage) in gpu_draw.stages.iter().zip(draw.stages.iter()) {
        uniforms.write(
            &gpu_stage.uniform,
            &DrawUniform::for_stage(draw.model, stage, lightmap_enable, 0.0),
        );
    }
}
