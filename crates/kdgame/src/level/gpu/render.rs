//! Кадр `GpuLevel`: `render`, порядок отрисовки и статистика отправки.

use super::*;

/// Одна из трёх групп, которые основной проход [`GpuLevel::render`] отправляет в порядке [`SUBMISSION_ORDER`]. Заведена, чтобы правило «население между корзинами» было простым фактом данных, проверяемым тестом напрямую, а не видимым лишь сквозь живой снимок пикселей.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SubmissionGroup {
    /// Непрозрачная корзина (первый список `GpuLevel::draw_order_culled`): обычная геометрия уровня с записью глубины, в порядке по материалам.
    Opaque,
    /// Всё население уровня (`SkinPass::draw`) и его тени (`ShadowPass::draw`) — обычная геометрия с тестом глубины (тени без записи), для смешивания как непрозрачная.
    Population,
    /// Прозрачная корзина (второй список `GpuLevel::draw_order_culled`), от дальнего к ближнему.
    Transparent,
    /// Тактическая гекс-накладка ([`GridPass::draw`]): МЕЖДУ непрозрачным проходом (мир, тела, непрозрачные объекты) и прозрачным (смешиваемые материалы, стекло) — как кадр оригинала {ДИЗ 0x4034F0}: `sub_4513F0` (тела), `sub_50DDE0` → `sub_585D60` (гексы), затем второй проход уровня `slot 60 (camera, 1)` и объекты `sub_431250(camera, 1)`. Глубину накладка не пишет, поэтому всё, что смешивается ПОСЛЕ неё, ложится поверх.
    GridOverlay,
}

/// Порядок, в котором основной проход [`GpuLevel::render`] отправляет [`SubmissionGroup`]: население уже в буфере глубины, когда смешиваемые фрагменты прозрачной корзины решают, что просвечивает (тело за окном — приглушённым за стеклом, а не выскакивать перед ним). `render` итерирует константу, а не три отдельных блока, поэтому перестановка здесь — та же правка кода, что перестановка настоящей отправки.
pub(super) const SUBMISSION_ORDER: [SubmissionGroup; 4] = [
    SubmissionGroup::Opaque,
    SubmissionGroup::Population,
    SubmissionGroup::GridOverlay,
    SubmissionGroup::Transparent,
];

#[cfg(feature = "gpu")]
thread_local! {
    static SCREEN_UNIFORM_WRITES: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

impl GpuLevel {
    /// Состояние двух потоков жребия анимации — только для проверки скрытых кадров.
    #[cfg(feature = "gpu")]
    pub fn animation_rng(&self, index: usize) -> Option<(u32, u32)> {
        self.character_pass.as_ref()?.animation_rng(index)
    }

    /// Диагностика GPU-теста: записи камеры и gamma на этом потоке.
    #[cfg(feature = "gpu")]
    pub fn screen_uniform_writes() -> u64 {
        SCREEN_UNIFORM_WRITES.get()
    }

    pub fn render(
        &mut self,
        frame: &mut GpuFrame<'_>,
        prepared: &PreparedLevel,
        camera: &Camera,
        floors: FloorVisibility,
        clock_seconds: f32,
        gamma: f32,
    ) -> Result<(), GpuError> {
        self.render_frame(frame, prepared, camera, floors, clock_seconds, gamma, true)
    }

    /// Кадр, который никто не увидит: всё продвижение состояния [`Self::render`] (очереди пушей, позы и жребии тел, частицы, сетка, загрузка интерфейса), но без кодирования проходов отрисовки. `frame.color` не трогается.
    pub fn render_unseen(
        &mut self,
        frame: &mut GpuFrame<'_>,
        prepared: &PreparedLevel,
        camera: &Camera,
        floors: FloorVisibility,
        clock_seconds: f32,
        gamma: f32,
    ) -> Result<(), GpuError> {
        self.render_frame(frame, prepared, camera, floors, clock_seconds, gamma, false)
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "общий хвост двух публичных входов"
    )]
    fn render_frame(
        &mut self,
        frame: &mut GpuFrame<'_>,
        prepared: &PreparedLevel,
        camera: &Camera,
        floors: FloorVisibility,
        clock_seconds: f32,
        gamma: f32,
        draw: bool,
    ) -> Result<(), GpuError> {
        let limits = frame.device.limits();
        // Покадровое тождество без коллизий и за O(1): неизменяемые снимки `Arc` обязаны быть теми же аллокациями, а bounds — малое точное значение; полная проверка пакетов — при создании.
        validate_target_limits(frame.width, frame.height, &limits)?;
        self.check_prepared_identity(prepared)?;
        self.refresh_targets(frame, &limits)?;
        // Слить очередь оверрайдов матриц ДО цикла uniform — контракт «вызывающий кладёт, `render` заливает»; повторные пуши одного дроу безвредны (побеждает последний), сцена пушит каждый кадр только свои анимируемые детали.
        for (draw_index, model) in self.pending_draw_model_overrides.drain(..) {
            self.draw_model_overrides.insert(draw_index, model);
        }
        // Обновление поз ниже читает Camera на CPU, но скрытый кадр не
        // кодирует ни одного прохода, читающего uniform камеры, стадий или blit.
        if draw {
            self.upload_camera(frame, camera);
            self.upload_draw_uniforms(frame, prepared, camera, clock_seconds);
            self.upload_blit_uniform(frame, gamma);
        }
        // {ПСК sub_4034F0} 3D-блок кадра гасит `byte_70BC94` (его пишет `sub_522560` из `HMForm`): под занавесом мир не рисуется вовсе, а не рисуется и затирается чёрным. Занавес и ролик этот кадр всё равно закрывают целиком.
        if !self.pending_curtain {
            self.route_modern_fx(frame, prepared);
            self.update_world_passes(frame, camera, clock_seconds);
            if draw {
                self.encode_main_pass(frame, prepared, camera, floors)?;
                if let Some(modern) = self.modern_fx.as_mut() {
                    modern.encode(
                        frame,
                        camera,
                        &self.camera_bind_group,
                        &self.color.view,
                        &self.depth.view,
                        (self.depth_size, self.stats.depth_generation),
                    );
                }
            }
        }
        if draw {
            self.encode_present_pass(frame);
            // pending_ui — полный текущий снимок, а не очередь изменений:
            // первый показ после скрытой серии увидит и новый атлас, и новый размер.
            self.draw_interface(frame);
        }
        Ok(())
    }

    /// Покадровое тождество подготовленных данных с теми, по которым создан уровень.
    /// YOLO «современные взрывы»: отложенные спрайты кадра делятся между YOLO-проходом (строится здесь при первом включении) и обычным проходом событийных эффектов; без галки YOLO-проход гасится.
    fn route_modern_fx(&mut self, frame: &GpuFrame<'_>, prepared: &PreparedLevel) {
        let Some(groups) = self.modern_fx_pending.take() else {
            if let Some(modern) = self.modern_fx.as_mut() {
                modern.clear();
            }
            return;
        };
        let modern = self.modern_fx.get_or_insert_with(|| {
            super::modern_fx::ModernFx::create(frame, prepared, &self.layouts.camera)
        });
        let classic = modern.take_sprites(groups);
        if let Some(pass) = self.event_particle_pass.as_mut() {
            let indexed = classic
                .into_iter()
                .filter_map(|(material, sprites)| {
                    self.event_material_index
                        .get(&material)
                        .map(|index| (*index, sprites))
                })
                .collect();
            pass.set_event_sprites(indexed);
        }
    }

    fn check_prepared_identity(&self, prepared: &PreparedLevel) -> Result<(), GpuError> {
        if !Arc::ptr_eq(&self.prepared_draws, &prepared.draws)
            || !Arc::ptr_eq(&self.prepared_textures, &prepared.textures)
            || !Arc::ptr_eq(&self.prepared_texture_keys, &prepared.texture_keys)
            || self.prepared_bounds != prepared.bounds
            || self.lightmapped != prepared.lightmap.is_some()
            || !Arc::ptr_eq(&self.prepared_halos, &prepared.halos)
            || !Arc::ptr_eq(&self.prepared_particles, &prepared.particles)
            || !Arc::ptr_eq(&self.prepared_character_kinds, &prepared.character_kinds)
            || !Arc::ptr_eq(&self.prepared_characters, &prepared.characters)
            || !same_shadow_material(
                self.prepared_shadow_material.as_ref(),
                prepared.shadow_material.as_ref(),
            )
            || !Arc::ptr_eq(&self.prepared_grid_materials, &prepared.grid_materials)
        {
            return Err(GpuError::ResourceMismatch);
        }
        Ok(())
    }

    /// Пересборка целей при смене размера и blit-пайплайна при смене формата.
    fn refresh_targets(
        &mut self,
        frame: &GpuFrame<'_>,
        limits: &wgpu::Limits,
    ) -> Result<(), GpuError> {
        let target = world_target_size(
            (frame.width, frame.height),
            self.world_resolution,
            self.render_scale,
        );
        if self.depth_size != target {
            self.depth = create_depth(frame.device, target.0, target.1, limits)?;
            self.color = create_color_target(frame.device, target.0, target.1, limits)?;
            // 1:1 — точечно, как всегда; растягивание уменьшенной цели — билинейно.
            let sampler = if target == (frame.width, frame.height) {
                &self.samplers.color
            } else {
                &self.samplers.color_smooth
            };
            self.blit_bind_group = create_blit_bind_group(
                frame.device,
                &self.color.view,
                sampler,
                &self.blit_uniform,
                &self.blit_bind_group_layout,
            );
            self.depth_size = target;
            self.stats.depth_generation = self.stats.depth_generation.saturating_add(1);
        }
        if self.format != frame.format {
            // От настоящего формата поверхности вызывающего зависит только крошечный present/blit-пайплайн; основные пайплайны материалов/стадий целят в константный `LEVEL_COLOR_FORMAT` и здесь не пересобираются (решение о пространстве смешивания).
            self.blit_pipeline = create_blit_pipeline(
                frame.device,
                frame.format,
                &self.blit_shader,
                &self.blit_pipeline_layout,
            );
            self.format = frame.format;
            self.stats.pipeline_generation = self.stats.pipeline_generation.saturating_add(1);
        }
        Ok(())
    }

    /// Заливка uniform камеры.
    fn upload_camera(&self, frame: &GpuFrame<'_>, camera: &Camera) {
        let aspect = frame.width as f32 / frame.height as f32;
        #[cfg(feature = "gpu")]
        SCREEN_UNIFORM_WRITES.set(SCREEN_UNIFORM_WRITES.get() + 1);
        frame.queue.write_buffer(
            &self.camera_buffer,
            0,
            bytemuck::bytes_of(&CameraUniform {
                view_projection: camera.view_projection_matrix(aspect).to_cols_array(),
                view: camera.view_matrix().to_cols_array(),
                debug_base_override: self.debug_lightmap.base_override(),
                _padding: [0.0; 3],
            }),
        );
    }

    /// Покадровая перезапись uniform стадий (небо, анимация, оверрайды матриц).
    fn upload_draw_uniforms(
        &mut self,
        frame: &GpuFrame<'_>,
        prepared: &PreparedLevel,
        camera: &Camera,
        clock_seconds: f32,
    ) {
        // Покадровая перезапись uniform покрывает ДВЕ причины, по которым `DrawUniform` стадии не
        // остаётся как при `create`: `Floor::Sky` пере-центрируется на камеру (`level/skybox.rs`);
        // стадия с [`PreparedStage::has_per_frame_animation`] (волновой `rgbGen`/`alphaGen` или
        // динамический `tcMod`) пересчитывает `tex_transform`/`color_multiplier` от
        // `clock_seconds`. Стадия бывает обеими сразу (слои облаков skybox, `MULTIPASS-AND-SKY.md`
        // Q4), поэтому ОДИН цикл; остальные uniform пишутся при `create`.
        let sky_model = Mat4::from_translation(camera.position()).to_cols_array();
        for (draw_index, draw) in self.draws.iter().enumerate() {
            let prepared_draw = &prepared.draws[draw_index];
            let is_sky = draw.floor == Floor::Sky;
            // Оверрайд матрицы детали тоже причина писать uniform в этом кадре.
            let overridden = self.draw_model_overrides.get(&draw_index);
            for (stage_index, stage) in draw.stages.iter().enumerate() {
                let prepared_stage = &prepared_draw.stages[stage_index];
                let animated = prepared_stage.has_per_frame_animation();
                if !is_sky && !animated && overridden.is_none() {
                    continue;
                }
                let model = if is_sky {
                    sky_model
                } else if let Some(model) = overridden {
                    *model
                } else {
                    prepared_draw.model
                };
                // У неанимированной стадии результат от часов не зависит (цепочка из одних `scale`, без волны).
                let lightmap_enable =
                    if !prepared_draw.folds_lightmap || prepared_draw.state.lightmapped {
                        1.0
                    } else {
                        0.0
                    };
                self.stage_uniforms.write(
                    &stage.uniform,
                    &DrawUniform::for_stage(model, prepared_stage, lightmap_enable, clock_seconds),
                );
            }
        }
        // Одна заливка на кусок вместо `write_buffer` на стадию.
        self.stage_uniforms.flush(frame.queue);
    }

    /// Uniform present-blit.
    fn upload_blit_uniform(&self, frame: &GpuFrame<'_>, gamma: f32) {
        // Побайтно точное разрешение (решение о пространстве смешивания): `frame.format.is_srgb()` значит, что железо само кодирует при записи, поэтому blit обязан предварительно декодировать (`gamma_to_linear`) всё, что сэмплирует из уже гамма-кодированной промежуточной цели, возвращая точные байты; не-sRGB `frame.format` поправки не требует.
        #[cfg(feature = "gpu")]
        SCREEN_UNIFORM_WRITES.set(SCREEN_UNIFORM_WRITES.get() + 1);
        frame.queue.write_buffer(
            &self.blit_uniform,
            0,
            bytemuck::bytes_of(&BlitUniform {
                apply_gamma_to_linear: if frame.format.is_srgb() { 1.0 } else { 0.0 },
                gamma,
                _padding: [0.0; 2],
            }),
        );
    }

    /// Обновление спрайтовых проходов, населения, теней и сетки перед основным проходом.
    fn update_world_passes(&mut self, frame: &GpuFrame<'_>, camera: &Camera, clock_seconds: f32) {
        // Оба спрайтовых прохода делают билборд по тем же двум осям камеры — выводятся один раз.
        let camera_right = camera.right();
        let camera_up = camera_right.cross(camera.forward());
        if let Some(halos) = self.halo_pass.as_mut() {
            halos.update(
                frame.queue,
                camera.position(),
                camera_right,
                camera_up,
                clock_seconds,
            );
        }
        // Блики трассеров (`LensFlareEffect`) берут размер кадра (центр `C` у `sub_4E75E0`) и пирамиду вида (отсечение по ящику головы).
        let screen = crate::level::particle_pass::ScreenProjection {
            view_projection: camera
                .view_projection_matrix(frame.width as f32 / frame.height as f32),
            width: frame.width as f32,
            height: frame.height as f32,
        };
        // Частицы идут на тех же уровневых часах, что анимация материалов и ореолы, поэтому капчур с зафиксированными часами даёт те же частицы каждый запуск.
        if let Some(particles) = self.particle_pass.as_mut() {
            particles.set_screen(screen);
            particles.update(
                frame.queue,
                camera_right.into(),
                camera_up.into(),
                clock_seconds,
            );
        }
        // Тот же билборд-конвейер для событийных эффектов. Собственных систем у прохода нет, `update` лишь перестраивает четырёхугольники по спрайтам, положенным `set_event_effect_sprites`; симуляцию двигает `EffectManager::tick` в `GameScene::tick`, а не рендер.
        if let Some(modern) = self.modern_fx.as_mut() {
            modern.update(
                frame.queue,
                screen,
                camera_right.into(),
                camera_up.into(),
                clock_seconds,
            );
        }
        if let Some(events) = self.event_particle_pass.as_mut() {
            events.set_screen(screen);
            events.update(
                frame.queue,
                camera_right.into(),
                camera_up.into(),
                clock_seconds,
            );
        }
        // Расходует то, что `Self::set_character_transform_override` поставил с прошлого `render`, ДО обновления позы/деформации: `SkinPass::set_transform` трогает только жёсткое положение/поворот деформированной позы, поэтому тот же `update` сразу пере-деформирует и перезагрузит тело на новом месте, а не кадром позже.
        if let Some(characters) = self.character_pass.as_mut() {
            for (index, position, facing_degrees) in self.pending_character_overrides.drain(..) {
                characters.set_transform(index, position, facing_degrees);
            }
        }
        // Расходует очередь `Self::set_character_stance_pools_override` ДО заказов действий ниже: смена стойки меняет, против КАКОЙ СТРОКИ матрицы клипов разрешается каждое действие (`sub_449800`), и тело, присевшее и пошедшее в одном кадре, обязано разрешить `Walk` против приседа, а не стойки. (Обратный порядок тоже верен — смена пулов перевыбирает текущее действие, — но этот совпадает с вызовами оригинала: `sub_545FC0` на клик, действие от кода движения потом.)
        if let Some(characters) = self.character_pass.as_mut() {
            for (index, pools) in self.pending_character_stance_pools.drain(..) {
                characters.set_character_stance_pools(index, pools, clock_seconds);
            }
        }
        // `R4d`: сперва ВОССТАНОВЛЕНИЕ движения из записей реестра (ветка сборки уровня), затем заказы этого кадра: восстановленное состояние прошлое, заказ свежий, и побеждать обязан заказ.
        if let Some(characters) = self.character_pass.as_mut() {
            for (index, action, since_clock, fixed_clip) in
                self.pending_character_action_restores.drain(..)
            {
                characters.restore_character_action(index, action, since_clock, fixed_clip);
            }
        }
        // Расходует очередь `Self::set_character_action_override` с прошлого `render` — тот же порядок «применить до своего `update`», что у трансформов выше, и по той же причине: `SkinPass::set_character_action` только задаёт, КАКОЙ клип/смешивание теперь играет, а сэмплирует/деформирует/загружает `update` (сразу ниже); применив заказ первым, телу, только начавшему идти, анимируется с этого кадра, а не кадром позже. Соседняя очередь — запрос того же рода, но с вариантом клипа, УЖЕ выбранным стороной логики (клип смерти трупа): один приказ, один вариант через любое число пересборок.
        if let Some(characters) = self.character_pass.as_mut() {
            for (index, action) in self.pending_character_action_overrides.drain(..) {
                characters.set_character_action(index, action, clock_seconds);
            }
            for (index, action, clip) in self.pending_character_action_clip_overrides.drain(..) {
                characters.set_character_action_clip(index, action, clock_seconds, clip);
            }
        }
        // Очередь `Self::set_character_kind_override`: смена облика (`sub_449430`) идёт ДО пропа и `update`, чтобы этот же кадр уже нёс новый меш с позой по новой привязке.
        if let Some(characters) = self.character_pass.as_mut() {
            for (index, kind) in self.pending_character_kinds.drain(..) {
                characters.set_character_kind(frame.device, index, kind);
            }
        }
        // Очередь `Self::set_character_held_kind_override`: предмет в правой руке следует за АКТИВНЫМ предметом (`sub_548020`). Применяется до обновления населения по причине всех оверрайдов выше: тот же `update` ставит НОВЫЙ предмет по позе этого кадра, а не рисует старое оружие ещё кадр.
        if let Some(characters) = self.character_pass.as_mut() {
            for (index, kind) in self.pending_character_held_kinds.drain(..) {
                characters.set_held_kind(frame.device, index, kind);
            }
        }
        // Слить очередь моделей лежащих предметов ДО обновления населения (контракт «вызывающий кладёт, `render` заливает»). Список пересылается целиком каждый кадр, но `SkinPass::set_scattered_items` сам пропускает кадр без изменений, так что неподвижный дроп буферов не перестраивает.
        if let Some((kinds, items)) = self.pending_scattered_items.take() {
            if let Some(characters) = self.character_pass.as_mut() {
                characters.set_scattered_items(frame.device, frame.queue, &kinds, &items);
            }
        }
        // Население идёт на тех же уровневых часах: капчур с зафиксированными часами даёт те же позы каждый запуск (как ореолы и частицы).
        if let Some(characters) = self.character_pass.as_mut() {
            characters.set_unthrottled(&self.unthrottled_characters);
            // Кого кадр рисует, решает, каким телам `update` считает вершины (остальным — по требованию, для теней, курсора и пуль). Пирамида — по ТОЙ ЖЕ матрице, что ушла в uniform камеры.
            characters.set_view(
                self.hidden_character,
                &self.unseen_characters,
                Some(camera.view_projection_matrix(frame.width as f32 / frame.height as f32)),
            );
            characters.update(frame.queue, clock_seconds);
        }
        // Тени читают ТОЛЬКО ЧТО обновлённые деформированные вершины населения (`ShadowPass::update`), поэтому идут после обновления населения на тех же часах. `shadow_pass` существует только вместе с `character_pass` (`Self::create`), так что этот паттерн защитный. Сет невидимых (туман войны) приходит теням ЗДЕСЬ, до их `update`: вырожденные квады строятся в нём же, отдельного места «применить» у теней нет.
        if let (Some(shadows), Some(characters)) =
            (self.shadow_pass.as_mut(), self.character_pass.as_ref())
        {
            shadows.set_unseen(&self.unseen_characters);
            shadows.update(frame.queue, characters, clock_seconds);
        }
        // Расходует то, что `Self::set_grid_overlay` поставил с прошлого `render` (контракт «вызывающий кладёт, `render` заливает»). `take()`, чтобы кадр без нового (обычно: `GameScene` зовёт `set_grid_overlay` только при изменении своего кэша) ничего не делал; поверх у `GridPass::update` отдельный пропуск по равенству содержимого для вызывающего, толкающего те же слои снова.
        if let Some(layers) = self.pending_grid_overlay.take() {
            if let Some(grid) = self.grid_pass.as_mut() {
                grid.update(frame.device, frame.queue, &layers);
            }
        }
        // Тот же контракт для пятого слота — белые контуры зон видимости; содержимое меняется независимо от четырёх слоёв гексов.
        if let Some(strokes) = self.pending_visibility_contours.take() {
            if let Some(grid) = self.grid_pass.as_mut() {
                grid.update_contours(frame.device, frame.queue, &strokes);
            }
        }
    }

    /// Основной проход мира: корзины, население, спрайтовые слои.
    fn encode_main_pass(
        &self,
        frame: &mut GpuFrame<'_>,
        prepared: &PreparedLevel,
        camera: &Camera,
        floors: FloorVisibility,
    ) -> Result<(), GpuError> {
        let mut pass = frame
            .encoder
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("level main pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.color.view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(CLEAR_COLOR),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth.view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                occlusion_query_set: None,
                multiview_mask: None,
                timestamp_writes: None,
            });
        pass.set_bind_group(0, &self.camera_bind_group, &[]);
        // Сначала непрозрачные draw'ы в порядке по материалам, затем прозрачная корзина от дальнего к ближнему по расстоянию от камеры до мирового центроида draw'а (считается каждый кадр: камера движется); обе корзины сперва фильтруются по `floors`. Население рисуется МЕЖДУ корзинами, а не после обеих: это обычная непрозрачная геометрия с записью глубины (текстура и ничего больше, `skin_pass.rs`), стадии прозрачной корзины глубину не пишут, и тело за прозрачной поверхностью (стеклом) обязано быть в буфере глубины до того, как её фрагментный шейдер решает, что просвечивает.
        //
        // Цикл ведёт [`SUBMISSION_ORDER`], а не три блока: перенос группы населения после прозрачной — правка одного литерала массива, которую ловит дешёвый тест без GPU (`tests::submission_order_draws_the_population_and_the_grid_before_the_transparent_bucket`), а не живой снимок пикселей, которого тесты не гоняли.
        let aspect = frame.width as f32 / frame.height as f32;
        let (opaque, transparent, culled) = self.draw_order_culled(
            prepared,
            camera,
            floors,
            self.view_culling
                .then(|| view_planes(camera.view_projection_matrix(aspect))),
        );
        let mut counters = DrawCounters {
            floor_visible: opaque.len() + transparent.len() + culled,
            culled,
            ..DrawCounters::default()
        };
        for group in SUBMISSION_ORDER {
            match group {
                SubmissionGroup::Opaque => {
                    let mut state = DrawState::default();
                    for &index in &opaque {
                        self.draw_one(&mut pass, prepared, index, &mut state)?;
                    }
                    counters.add(&state);
                }
                SubmissionGroup::Population => {
                    if let Some(characters) = self.character_pass.as_ref() {
                        // ≙ `sub_445B70`: тело, внутри которого камера, не рисуется; у оригинала тело функции — `camera mode == 2 && mesh == dword_70E844`. Тем же списком кадр не рисует НЕЗАМЕЧЕННЫХ врагов (туман войны): множество одно на проход тел и теней (`Self::set_unseen_characters`).
                        characters.draw_with_hidden(
                            &mut pass,
                            &self.camera_bind_group,
                            self.hidden_character,
                            &self.unseen_characters,
                        );
                    }
                    // Тени сразу после тел, что их отбрасывают, и до прозрачной корзины (`level/shadow_pass.rs`, «Order in the frame»): смешиваемая наземная декаль читает глубину всего непрозрачного (`depth_write: false` — тень сама ничего не закрывает); здесь она остаётся в группе с твёрдой геометрией, а не с декоративными слоями эффектов уровня.
                    if let Some(shadows) = self.shadow_pass.as_ref() {
                        shadows.draw(&mut pass, &self.camera_bind_group);
                    }
                }
                SubmissionGroup::Transparent => {
                    let mut state = DrawState::default();
                    for &index in &transparent {
                        self.draw_one(&mut pass, prepared, index, &mut state)?;
                    }
                    counters.add(&state);
                }
                SubmissionGroup::GridOverlay => {
                    // `sub_585D60`: слои рисуются сразу (`sub_4969D0` → `sub_496860`), материалы `*_grid` — смешиваемые, глубину не пишут (`sub_4B36B0`: запись только у нулевой стадии непрозрачного материала). Тест глубины оставляет накладку за твёрдой геометрией, стекло из прозрачной корзины ложится на неё поверх.
                    if let Some(grid) = self.grid_pass.as_ref() {
                        grid.draw(&mut pass, &self.camera_bind_group);
                    }
                }
            }
        }
        self.draw_counters.set(counters);
        // Ореолы последними: аддитивные, с тестом глубины без записи, обязаны видеть готовый буфер глубины всего твёрдого перед ними; их вершины перестроены выше, до прохода.
        if let Some(halos) = self.halo_pass.as_ref() {
            halos.draw(&mut pass, &self.camera_bind_group);
        }
        // Частицы после твёрдой геометрии по той же причине и с теми же правилами глубины: смешиваются, с тестом глубины без записи, поэтому то, что перед ними, уже должно быть в буфере; их вершины перестроены выше.
        if let Some(particles) = self.particle_pass.as_ref() {
            particles.draw(&mut pass, &self.camera_bind_group);
        }
        // Событийные эффекты — последними из мира: смешиваются и глубину не пишут, как всё спрайтовое; вспышка взрыва обязана лечь ПОВЕРХ дыма уровня, а не под ним.
        if let Some(events) = self.event_particle_pass.as_ref() {
            events.draw(&mut pass, &self.camera_bind_group);
        }
        Ok(())
    }

    /// Проход показа: blit цветовой цели (или занавес).
    fn encode_present_pass(&self, frame: &mut GpuFrame<'_>) {
        // Слот 15 `HiddenMovementScreen` (`sub_474CC0`) открывается `device->Clear(0, 0, D3DCLEAR_TARGET, 0x00000000, 1.0f, 0)` — цвет НОЛЬ поверх мира, который движок только что дорисовал. Это и есть `pending_curtain`: present-blit всё равно делает очистку, но чёрным вместо [`CLEAR_COLOR`] и БЕЗ самого blit — от уровня до интерфейсного прохода ничего не доживает. Так кадр чёрный при любом размере окна (шипнутая подложка 640x480, всё вне неё — очистка), а не чёрный квад в оверлее.
        let curtain = self.pending_curtain;
        let mut pass = frame
            .encoder
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("level present blit"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: frame.color,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(if curtain {
                            CURTAIN_COLOR
                        } else {
                            CLEAR_COLOR
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                multiview_mask: None,
                timestamp_writes: None,
            });
        if !curtain {
            pass.set_pipeline(&self.blit_pipeline);
            pass.set_bind_group(0, &self.blit_bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
    }

    /// Интерфейс последним, поверх готового кадра.
    fn draw_interface(&mut self, frame: &mut GpuFrame<'_>) {
        // Интерфейс последним, поверх готового кадра: отдельный проход с `LoadOp::Load`, а не ещё один draw внутри blit-прохода выше — blit ОЧИЩАЕТ вложение, и нарисованное до него стёрлось бы, а оверлею нужно альфа-смешивание с тем, что blit только что записал.
        {
            let ui = self.ui_pass.get_or_insert_with(|| {
                crate::level::ui_pass::UiPass::create(frame.device, frame.format)
            });
            ui.set_frame(
                frame.device,
                frame.queue,
                &self.pending_ui,
                frame.width,
                frame.height,
                // HiDPI: координаты квадов — логические пиксели раскладки, этот проход — шов, умножающий их обратно на физический framebuffer (`UiPass::set_frame`). Множитель берётся как есть: уровень выставляет в `scale_factor` итог своего режима (целый, а с HD-картинками в «авто» — кратный 1/16).
                frame.scale_factor,
            );
        }
        if let Some(ui) = self.ui_pass.as_ref() {
            if ui.quads_drawn() > 0 {
                let mut pass = frame
                    .encoder
                    .begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("level interface overlay"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: frame.color,
                            resolve_target: None,
                            depth_slice: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Load,
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        depth_stencil_attachment: None,
                        occlusion_query_set: None,
                        multiview_mask: None,
                        timestamp_writes: None,
                    });
                ui.draw(&mut pass);
            }
        }
    }

    /// Индексы непрозрачных draw'ов в прежнем порядке по материалам и отдельно индексы прозрачной корзины от дальнего к ближнему (после фильтра обеих по `floors`). Два списка, а не один склеенный, чтобы `render` отправлял вызовы населения МЕЖДУ ними. `prepared.draws` индекс-параллелен `self.draws` по проверке тождества `Arc::ptr_eq` выше в `render`.
    /// Плюс отсечение: при `planes` draw, чей ящик (с текущей матрицей, у переопределённых дверей и лифтов — с переопределённой) целиком вне пирамиды видимости, в списки не попадает, а считается в третьем значении. Небо и draw без ящика не отсекаются никогда.
    pub(super) fn draw_order_culled(
        &self,
        prepared: &PreparedLevel,
        camera: &Camera,
        floors: FloorVisibility,
        planes: Option<[glam::Vec4; 6]>,
    ) -> (Vec<usize>, Vec<usize>, usize) {
        let mut opaque = Vec::with_capacity(self.draws.len());
        let mut transparent: Vec<(usize, f32)> = Vec::new();
        let mut culled = 0;
        let camera_position = camera.position();
        for (index, draw) in self.draws.iter().enumerate() {
            if !self.floor_visible(draw.floor, floors) {
                continue;
            }
            let prepared_draw = &prepared.draws[index];
            if let (Some(planes), Some((low, high))) = (planes.as_ref(), draw.local_box) {
                let model = match self.draw_model_overrides.get(&index) {
                    Some(model) => Mat4::from_cols_array(model),
                    None => Mat4::from_cols_array(&prepared_draw.model),
                };
                if box_outside_planes(planes, &model, low, high) {
                    culled += 1;
                    continue;
                }
            }
            if draw.transparent {
                // Центроид — по матрице из `prepared` (как до отсечения): порядок прозрачных от переопределения не зависит.
                let model = Mat4::from_cols_array(&prepared_draw.model);
                let centroid = Vec3::from_array(prepared_draw.centroid);
                let world_centroid = model.transform_point3(centroid);
                transparent.push((index, world_centroid.distance_squared(camera_position)));
            } else {
                opaque.push(index);
            }
        }
        // От дальнего: расстояния — квадраты евклидовой нормы конечных проверенных координат, не NaN, поэтому `total_cmp` здесь точен и полон.
        transparent.sort_by(|(_, a), (_, b)| b.total_cmp(a));
        (
            opaque,
            transparent.into_iter().map(|(index, _)| index).collect(),
            culled,
        )
    }

    /// Отправляет все стадии одного draw'а (индекс в `self.draws` и `prepared.draws`), общий для непрозрачного и прозрачного циклов `render`: вынесено, чтобы население рисовалось между ними без дублирования привязки пайплайна/текстуры по стадиям. `state` помнит, что уже привязано в этом проходе: совпавший конвейер, группу текстур и буферы повторно не ставит (результат тот же, меньше вызовов).
    pub(super) fn draw_one(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        prepared: &PreparedLevel,
        index: usize,
        state: &mut DrawState,
    ) -> Result<(), GpuError> {
        let draw = &self.draws[index];
        // Общий буфер привязывается целиком один раз, а положение draw'а в нём задают `base_vertex`/`first_index` — вместо двух привязок срезов на каждый draw. Срез не на границе вершины/индекса (пустой draw) — прежний путь.
        let vertex_size = std::mem::size_of::<GpuVertex>() as u64;
        let (first_index, base_vertex) = if draw.vertex.offset.is_multiple_of(vertex_size)
            && draw.index.offset.is_multiple_of(4)
        {
            let key = (
                Arc::as_ptr(&draw.vertex.buffer),
                Arc::as_ptr(&draw.index.buffer),
            );
            if state.buffers != Some(key) {
                pass.set_vertex_buffer(0, draw.vertex.buffer.slice(..));
                // Индексы u32: basis `pd_5floor` несёт 74272 вершины.
                pass.set_index_buffer(draw.index.buffer.slice(..), wgpu::IndexFormat::Uint32);
                state.buffers = Some(key);
            }
            (
                (draw.index.offset / 4) as u32,
                (draw.vertex.offset / vertex_size) as i32,
            )
        } else {
            pass.set_vertex_buffer(0, draw.vertex.slice());
            pass.set_index_buffer(draw.index.slice(), wgpu::IndexFormat::Uint32);
            state.buffers = None;
            (0, 0)
        };
        // Один draw-вызов на стадию по порядку над теми же буферами.
        for (stage_index, stage) in draw.stages.iter().enumerate() {
            // `KDR_DEBUG_LIGHTMAP_ONLY`: оставить только базовую стадию (текстуру которой шейдеры заменяют плоским серым) и стадии `$lightmap`, умножающие на неё; аддитивная или отражающая стадия сверху смыла бы именно локальные детали, ради которых диагностика.
            if self.debug_lightmap != LightmapDebug::Off
                && stage_index > 0
                && stage.pipeline_key.shader != ShaderKind::StageLightmap
            {
                continue;
            }
            let texture = &self.textures[stage.texture];
            let texture_bind_group = if stage.pipeline_key.shader == ShaderKind::FoldedPair {
                // Группы пары нет только у слоя-атласа без атласа — план куска такого не складывает.
                let Some(pair) = &stage.pair_bind_group else {
                    continue;
                };
                pair
            } else if stage.clamp {
                &texture.clamp_bind_group
            } else {
                &texture.wrap_bind_group
            };
            if state.pipeline != Some(stage.pipeline_key) {
                // Инвариант: пайплайн построен для ключа каждой стадии при `create` (`keys` в `create` — ровно `self.draws.iter().flat_map(|draw| draw.stages...)`). Сегодня держится; возвращается `GpuError`, а не паника/`expect`: крейт на путях данных без паник.
                let Some(pipeline) = self.pipelines.get(&stage.pipeline_key) else {
                    return Err(GpuError::MissingPipeline {
                        draw: prepared.draws[index].name.clone(),
                    });
                };
                pass.set_pipeline(pipeline);
                state.pipeline = Some(stage.pipeline_key);
                state.pipeline_sets += 1;
            }
            let texture_ptr: *const wgpu::BindGroup = texture_bind_group;
            if state.texture != Some(texture_ptr) {
                pass.set_bind_group(1, texture_bind_group, &[]);
                state.texture = Some(texture_ptr);
                state.bind_group_sets += 1;
            }
            // Uniform стадии у каждой стадии свой.
            pass.set_bind_group(2, &stage.bind_group, &[]);
            state.bind_group_sets += 1;
            pass.draw_indexed(first_index..first_index + draw.indices, base_vertex, 0..1);
            state.draw_calls += 1;
        }
        state.draws += 1;
        Ok(())
    }

    /// [`Floor::Unassigned`] рисуется всегда. [`FloorVisibility::GroundOnly`] оставляет только наименьший [`Floor::Numbered`] уровня (`self.ground_floor`) — «крыша снята» оригинала — и прячет остальные пронумерованные. У уровня вовсе без пронумерованных этажей (запасной путь `transient/floors`) `ground_floor == None`, и `GroundOnly` показывает ничего из пронумерованного, а не выбирает произвольный этаж.
    pub(super) fn floor_visible(&self, floor: Floor, floors: FloorVisibility) -> bool {
        match (floors, floor) {
            (FloorVisibility::All, _) | (_, Floor::Unassigned | Floor::Sky) => true,
            (FloorVisibility::GroundOnly, Floor::Numbered(number)) => {
                Some(number) == self.ground_floor
            }
        }
    }
}

/// Что уже привязано в проходе геометрии уровня и сколько вызовов ушло ([`GpuLevel::draw_one`]).
#[derive(Default)]
pub(super) struct DrawState {
    pipeline: Option<PipelineKey>,
    texture: Option<*const wgpu::BindGroup>,
    buffers: Option<(*const wgpu::Buffer, *const wgpu::Buffer)>,
    draws: usize,
    draw_calls: usize,
    pipeline_sets: usize,
    bind_group_sets: usize,
}

impl DrawCounters {
    fn add(&mut self, state: &DrawState) {
        self.submitted += state.draws;
        self.draw_calls += state.draw_calls;
        self.pipeline_sets += state.pipeline_sets;
        self.bind_group_sets += state.bind_group_sets;
    }
}

/// Шесть плоскостей пирамиды видимости из матрицы вида-проекции (глубина wgpu `0 <= z <= w`): лево, право, низ, верх, ближняя, дальняя; нормали направлены внутрь, не нормированы.
pub(super) fn view_planes(clip: Mat4) -> [glam::Vec4; 6] {
    let (x, y, z, w) = (clip.row(0), clip.row(1), clip.row(2), clip.row(3));
    [w + x, w - x, w + y, w - y, z, w - z]
}

/// Лежит ли ящик `low..high` (локальный, до `model`) ЦЕЛИКОМ вне пирамиды. Консервативно: сомнительное — «не вне». Мировой ящик — охват образа локального (точно для сдвигов и поворотов, шире для косых), расширенный на запас в округление. Матрица не аффинная — не отсекаем.
pub(super) fn box_outside_planes(
    planes: &[glam::Vec4; 6],
    model: &Mat4,
    low: Vec3,
    high: Vec3,
) -> bool {
    if model.x_axis.w != 0.0
        || model.y_axis.w != 0.0
        || model.z_axis.w != 0.0
        || model.w_axis.w != 1.0
        || !model.is_finite()
    {
        return false;
    }
    let center = (low + high) * 0.5;
    let half = (high - low) * 0.5;
    let world_center = model.transform_point3(center);
    let world_half = model.x_axis.truncate().abs() * half.x
        + model.y_axis.truncate().abs() * half.y
        + model.z_axis.truncate().abs() * half.z;
    // Запас на округление: у границы кадра пиксели решает растеризатор, а не наши f32.
    let pad = 0.05 + 1.0e-5 * (world_center.abs().max_element() + world_half.max_element());
    let (world_low, world_high) = (
        world_center - world_half - pad,
        world_center + world_half + pad,
    );
    planes.iter().any(|plane| {
        let farthest = Vec3::new(
            if plane.x >= 0.0 {
                world_high.x
            } else {
                world_low.x
            },
            if plane.y >= 0.0 {
                world_high.y
            } else {
                world_low.y
            },
            if plane.z >= 0.0 {
                world_high.z
            } else {
                world_low.z
            },
        );
        plane.truncate().dot(farthest) + plane.w < 0.0
    })
}

/// Измерительная сторона пакетирования/отсечения: что отправил бы один вызов [`GpuLevel::render`] для данной позы камеры и [`FloorVisibility`] — сколько `draw_indexed`, и сколько раз последовательные вызовы в порядке отправки `render` (непрозрачная корзина по материалам, затем прозрачная от дальнего) перепривязывают другой `PipelineKey` или другую bind group базовой текстуры. Зеркалит корзины/сортировку `draw_order` и ключ/текстуру по стадиям `create_draw`/`pipeline_key_for_stage`, но требует только [`PreparedLevel`] — без `wgpu::Device` и [`GpuLevel`], чтобы идти в CPU-тесте по настоящему корпусу 32 карт, а не только по нескольким картам GPU-капчуров.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub struct FrameSubmissionStats {
    /// [`PreparedDraw`], прошедшие фильтр `floors` (непрозрачная и прозрачная корзины вместе).
    pub visible_draws: usize,
    /// Отдельные вызовы `draw_indexed`: по одному на стадию каждого видимого draw'а.
    pub draw_calls: usize,
    /// Сколько из `draw_calls.saturating_sub(1)` соседних пар в порядке отправки привязывают другой `PipelineKey`, чем предыдущий.
    pub pipeline_switches: usize,
    /// Сколько из тех же пар привязывают другую bind group базовой текстуры (индекс текстуры + wrap/clamp).
    pub texture_switches: usize,
}

#[must_use]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn frame_submission_stats(
    prepared: &PreparedLevel,
    camera: &Camera,
    floors: FloorVisibility,
) -> FrameSubmissionStats {
    let ground_floor = prepared
        .draws
        .iter()
        .filter_map(|draw| match draw.floor {
            Floor::Numbered(number) => Some(number),
            Floor::Unassigned | Floor::Sky => None,
        })
        .min();
    let floor_visible = |floor: Floor| match (floors, floor) {
        (FloorVisibility::All, _) | (_, Floor::Unassigned | Floor::Sky) => true,
        (FloorVisibility::GroundOnly, Floor::Numbered(number)) => Some(number) == ground_floor,
    };
    let lightmapped = prepared.lightmap.is_some();
    let camera_position = camera.position();
    let mut opaque = Vec::with_capacity(prepared.draws.len());
    let mut transparent: Vec<(usize, f32)> = Vec::new();
    for (index, draw) in prepared.draws.iter().enumerate() {
        if !floor_visible(draw.floor) {
            continue;
        }
        if draw_is_transparent(&draw.state, &draw.stages) {
            let model = Mat4::from_cols_array(&draw.model);
            let centroid = Vec3::from_array(draw.centroid);
            let world_centroid = model.transform_point3(centroid);
            transparent.push((index, world_centroid.distance_squared(camera_position)));
        } else {
            opaque.push(index);
        }
    }
    transparent.sort_by(|(_, a), (_, b)| b.total_cmp(a));
    let order = opaque
        .into_iter()
        .chain(transparent.into_iter().map(|(index, _)| index));

    let mut stats = FrameSubmissionStats::default();
    let mut previous: Option<(PipelineKey, usize, bool)> = None;
    for index in order {
        let draw = &prepared.draws[index];
        stats.visible_draws += 1;
        let cull = effective_cull(draw.state.cull, draw.floor, draw.polarity);
        let front_face = effective_front_face(draw.floor, draw.polarity);
        for stage in &draw.stages {
            let key = pipeline_key_for_stage(
                stage,
                draw.folds_lightmap,
                lightmapped,
                cull,
                front_face,
                draw.floor,
            );
            let (texture_index, clamp) = match stage.source {
                StageSource::Texture(texture_index) => (texture_index, stage.clamp),
                StageSource::Lightmap => (draw.texture, false),
            };
            if let Some((previous_key, previous_texture, previous_clamp)) = previous {
                if previous_key != key {
                    stats.pipeline_switches += 1;
                }
                if previous_texture != texture_index || previous_clamp != clamp {
                    stats.texture_switches += 1;
                }
            }
            previous = Some((key, texture_index, clamp));
            stats.draw_calls += 1;
        }
    }
    stats
}
