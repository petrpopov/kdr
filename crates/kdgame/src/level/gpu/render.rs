//! Кадр `GpuLevel`: `render`, порядок отрисовки и статистика отправки.

use super::*;

/// One of the three groups [`GpuLevel::render`]'s main pass submits, in [`SUBMISSION_ORDER`]. Exists
/// (M4.7 review) so the population-between-the-buckets rule (module doc on `SUBMISSION_ORDER`'s own
/// use site) is a plain data fact a test can assert directly, rather than only visible by reading
/// past a live pixel capture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SubmissionGroup {
    /// The opaque bucket (`GpuLevel::draw_order`'s first list): ordinary depth-writing level
    /// geometry, in material-grouped order.
    Opaque,
    /// The level's whole population (`SkinPass::draw`) and its shadows (`ShadowPass::draw`) --
    /// both ordinary depth-writing/depth-tested-not-written geometry, same as opaque draws for
    /// blending purposes.
    Population,
    /// The transparent bucket (`GpuLevel::draw_order`'s second list), sorted back-to-front.
    Transparent,
}

/// The fixed order [`GpuLevel::render`]'s main pass submits [`SubmissionGroup`]s in: the population
/// must already be in the depth buffer before the transparent bucket's blended fragments decide
/// what shows through them (a body seen through a window must render dimmed/tinted behind the
/// glass, not popped in front of it -- `oracle/KNOWN_DIVERGENCES.md`'s M4.6 entry, the regression
/// this fixes). `render` iterates this constant directly rather than three separate inline blocks,
/// so reordering it here is the same code change as reordering the real submission.
pub(super) const SUBMISSION_ORDER: [SubmissionGroup; 3] = [
    SubmissionGroup::Opaque,
    SubmissionGroup::Population,
    SubmissionGroup::Transparent,
];

impl GpuLevel {
    pub fn render(
        &mut self,
        frame: &mut GpuFrame<'_>,
        prepared: &PreparedLevel,
        camera: &Camera,
        floors: FloorVisibility,
        clock_seconds: f32,
        gamma: f32,
    ) -> Result<(), GpuError> {
        let limits = frame.device.limits();
        // Per-frame identity is collision-free and O(1): immutable Arc snapshots must be the same
        // allocations, and bounds is a small exact value. Full packet validation is create-time.
        validate_target_limits(frame.width, frame.height, &limits)?;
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
        if self.depth_size != (frame.width, frame.height) {
            self.depth = create_depth(frame.device, frame.width, frame.height, &limits)?;
            self.color = create_color_target(frame.device, frame.width, frame.height, &limits)?;
            self.blit_bind_group = create_blit_bind_group(
                frame.device,
                &self.color.view,
                &self.color_sampler,
                &self.blit_uniform,
                &self.blit_bind_group_layout,
            );
            self.depth_size = (frame.width, frame.height);
            self.stats.depth_generation = self.stats.depth_generation.saturating_add(1);
        }
        if self.format != frame.format {
            // Only the tiny present/blit pipeline depends on the caller's real surface format; the
            // main per-material/per-stage pipelines target the constant `LEVEL_COLOR_FORMAT` and
            // never need rebuilding here (design doc's blending-space decision).
            self.blit_pipeline = create_blit_pipeline(
                frame.device,
                frame.format,
                &self.blit_shader,
                &self.blit_pipeline_layout,
            );
            self.format = frame.format;
            self.stats.pipeline_generation = self.stats.pipeline_generation.saturating_add(1);
        }
        let aspect = frame.width as f32 / frame.height as f32;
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
        // Per-frame uniform rewrite: covers TWO independent reasons a stage's `DrawUniform` cannot
        // stay fixed from `create` time --
        //  1. `Floor::Sky` (`Floor::Sky`'s own doc comment): re-centered on the CURRENT camera
        //     position every frame, since the cube's local geometry is built once around the
        //     origin (`level/skybox.rs`).
        //  2. a stage with [`PreparedStage::has_per_frame_animation`] (a wave-driven
        //     `rgbGen`/`alphaGen`, or dynamic `tcMod`) needs its `tex_transform`/`color_multiplier`
        //     re-evaluated from `clock_seconds` every frame.
        // A stage can be both at once (recon `MULTIPASS-AND-SKY.md` Q4's skybox cloud-glow layers
        // use `rgbGen wave`), so this is ONE merged loop rather than two separate ones that could
        // race to overwrite each other's write with a stale value -- every other stage's uniform
        // was written once at `create` and is intentionally left alone.
        let sky_model = Mat4::from_translation(camera.position()).to_cols_array();
        // Слить очередь оверрайдов матриц ДО цикла юниформ — контракт «вызывающий
        // кладёт, `render` заливает»; повторные пуши одного и того же дроу безвредны
        // (побеждает последний), и сцена пушит каждый кадр только свои анимируемые детали.
        for (draw_index, model) in self.pending_draw_model_overrides.drain(..) {
            self.draw_model_overrides.insert(draw_index, model);
        }
        for (draw_index, draw) in self.draws.iter().enumerate() {
            let prepared_draw = &prepared.draws[draw_index];
            let is_sky = draw.floor == Floor::Sky;
            // Оверрайд матрицы детали тоже причина писать юниформ в этом кадре.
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
                let (tex_transform, color_multiplier) = if animated {
                    evaluate_stage_animation(prepared_stage, clock_seconds)
                } else {
                    (IDENTITY_MAT4, [1.0, 1.0, 1.0, 1.0])
                };
                frame.queue.write_buffer(
                    &stage.uniform,
                    0,
                    bytemuck::bytes_of(&DrawUniform {
                        model,
                        uv_scale: prepared_stage.uv_scale,
                        alpha_ref: prepared_stage.alpha_test.unwrap_or(-1.0),
                        lightmap_enable: if !prepared_draw.folds_lightmap
                            || prepared_draw.state.lightmapped
                        {
                            1.0
                        } else {
                            0.0
                        },
                        tex_transform,
                        color_multiplier,
                    }),
                );
            }
        }
        // Byte-preserving resolve (design doc's blending-space decision): `frame.format.is_srgb()`
        // means the hardware auto-encodes on store, so the blit must pre-decode
        // (`gamma_to_linear`) whatever it samples from the already gamma-encoded intermediate
        // target, restoring the exact bytes; a non-sRGB `frame.format` needs no correction.
        frame.queue.write_buffer(
            &self.blit_uniform,
            0,
            bytemuck::bytes_of(&BlitUniform {
                apply_gamma_to_linear: if frame.format.is_srgb() { 1.0 } else { 0.0 },
                gamma,
                _padding: [0.0; 2],
            }),
        );
        // Both sprite passes billboard against the same two camera axes, so they are derived once.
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
        // Particles advance on the same level clock as material animation and halos, so a capture
        // that pins the clock gets the same particles every run.
        if let Some(particles) = self.particle_pass.as_mut() {
            particles.update(
                frame.queue,
                camera_right.into(),
                camera_up.into(),
                clock_seconds,
            );
        }
        // Блок D: тот же билборд-конвейер для событийных эффектов. Собственных систем у прохода
        // нет, поэтому `update` тут только перестраивает четырёхугольники по спрайтам, которые
        // положил `set_event_effect_sprites`, — их симуляцию двигает `EffectManager::tick`
        // в `GameScene::tick`, а не рендер.
        if let Some(events) = self.event_particle_pass.as_mut() {
            events.update(
                frame.queue,
                camera_right.into(),
                camera_up.into(),
                clock_seconds,
            );
        }
        // b: consumes whatever `Self::set_character_transform_override` queued since the last
        // `render` call, BEFORE the pose/deform update below -- `SkinPass::set_transform` only
        // touches the rigid position/rotation a deformed pose is placed at, so applying it first
        // means this same call's `update` immediately re-deforms and re-uploads the body at its new
        // spot rather than one frame late.
        if let Some(characters) = self.character_pass.as_mut() {
            for (index, position, facing_degrees) in self.pending_character_overrides.drain(..) {
                characters.set_transform(index, position, facing_degrees);
            }
        }
        // Consumes whatever `Self::set_character_stance_pools_override` queued, BEFORE the
        // action overrides below -- a stance swap changes WHICH ROW of the clip matrix every action
        // resolves against (`sub_449800`), so a body that crouches and starts walking in the same
        // frame must have its `Walk` request resolved against the crouch row, not the standing one.
        // (The reverse order also ends up correct, since a pool swap re-picks the current action
        // itself; this order is the one that matches the original's own call sequence, where
        // `sub_545FC0` runs on the click and the movement code requests its action afterwards.)
        if let Some(characters) = self.character_pass.as_mut() {
            for (index, pools) in self.pending_character_stance_pools.drain(..) {
                characters.set_character_stance_pools(index, pools, clock_seconds);
            }
        }
        // `R4d`: сперва ВОССТАНОВЛЕНИЕ движения из записей реестра (ветка сборки уровня), и
        // только потом заказы этого кадра ниже — восстановленное состояние прошлое, заказ свежий,
        // и побеждать обязан заказ.
        if let Some(characters) = self.character_pass.as_mut() {
            for (index, action, since_clock, fixed_clip) in
                self.pending_character_action_restores.drain(..)
            {
                characters.restore_character_action(index, action, since_clock, fixed_clip);
            }
        }
        // c: consumes whatever `Self::set_character_action_override` queued since the last
        // `render` call -- same "apply before this call's own `update`" ordering as the transform
        // overrides just above, and for the same reason: `SkinPass::set_character_action` only sets
        // up WHICH clip/blend is now playing, `SkinPass::update` (right below) is what actually
        // samples/deforms/uploads it, so applying the request first means a body that just started
        // walking animates from this very frame, not one frame late. The KDR-41 queue right beside
        // it is the SAME kind of request, only with the clip variant the LOGIC side already chose
        // (the corpse's death clip): one order, one variant, through any number of rebuilds.
        if let Some(characters) = self.character_pass.as_mut() {
            for (index, action) in self.pending_character_action_overrides.drain(..) {
                characters.set_character_action(index, action, clock_seconds);
            }
            for (index, action, clip) in self.pending_character_action_clip_overrides.drain(..) {
                characters.set_character_action_clip(index, action, clock_seconds, clip);
            }
        }
        // 2026-08-14 (round 3): whatever `Self::set_character_held_kind_override` queued -- the
        // prop in a body's right hand following its ACTIVE item (`sub_548020`). Applied here, ahead
        // of the population update below, for exactly the reason every override above is: the same
        // `update` call then places the NEW prop off this frame's own pose, rather than leaving the
        // old weapon drawn for one more frame.
        if let Some(characters) = self.character_pass.as_mut() {
            for (index, kind) in self.pending_character_held_kinds.drain(..) {
                characters.set_held_kind(frame.device, index, kind);
            }
        }
        // Слить очередь моделей лежащих предметов ДО обновления населения — тот же
        // контракт «вызывающий кладёт, `render` заливает», что у оверрайдов выше. Список
        // пересылается целиком каждый кадр, но `SkinPass::set_scattered_items` сам пропускает
        // кадр, в котором ничего не изменилось, так что неподвижный дроп буферов не перестаивает.
        if let Some((kinds, items)) = self.pending_scattered_items.take() {
            if let Some(characters) = self.character_pass.as_mut() {
                characters.set_scattered_items(frame.device, frame.queue, &kinds, &items);
            }
        }
        // The population advances on the same level clock: a pinned-clock capture gets the
        // same poses every run, the same determinism halos/particles already have.
        if let Some(characters) = self.character_pass.as_mut() {
            characters.update(frame.queue, clock_seconds);
        }
        // Shadows read back the population's JUST-updated deformed vertices (`ShadowPass::update`'s
        // own doc), so this runs after the population update above, on the same clock. `shadow_pass`
        // only ever exists alongside a `character_pass` (`Self::create`'s own gating), so this
        // pattern match is defensive rather than a real "one without the other" case.
        //
        // п.32 (туман войны): сет невидимых приходит теням ЗДЕСЬ, до их `update` — вырожденные
        // квады строятся в нём же, и отдельного места «применить» тени не имеют.
        if let (Some(shadows), Some(characters)) =
            (self.shadow_pass.as_mut(), self.character_pass.as_ref())
        {
            shadows.set_unseen(self.unseen_characters.clone());
            shadows.update(frame.queue, characters, clock_seconds);
        }
        // Consumes whatever `Self::set_grid_overlay` queued since the last `render` call --
        // see that method's own doc for the "caller sets, `render` uploads" contract this follows.
        // `take()` so a frame with nothing new pending (the common case: `GameScene` only calls
        // `set_grid_overlay` when its own cached content actually changed) does no work here at
        // all; `GridPass::update` has its own, separate, content-equality skip on top of this for a
        // caller that pushes the SAME layers again anyway.
        if let Some(layers) = self.pending_grid_overlay.take() {
            if let Some(grid) = self.grid_pass.as_mut() {
                grid.update(frame.device, frame.queue, &layers);
            }
        }
        // Тот же контракт для пятого слота — белые контуры зон
        // видимости; содержимое меняется независимо от четырёх слоёв гексов.
        if let Some(strokes) = self.pending_visibility_contours.take() {
            if let Some(grid) = self.grid_pass.as_mut() {
                grid.update_contours(frame.device, frame.queue, &strokes);
            }
        }
        {
            let mut pass = frame
                .encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("level main pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &self.color.view,
                        resolve_target: None,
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
                    timestamp_writes: None,
                });
            pass.set_bind_group(0, &self.camera_bind_group, &[]);
            // Task B6: opaque draws first in the existing material-grouped order, then the
            // transparent bucket sorted back-to-front by distance from the camera to the draw's
            // world-space centroid, recomputed every frame since the camera moves. M2.4 filters
            // both buckets by `floors` first. the population draws BETWEEN the two buckets,
            // not after both (`oracle/KNOWN_DIVERGENCES.md`'s M4.6 entry) -- it is ordinary opaque,
            // depth-writing geometry (a texture and nothing else, `skin_pass.rs`'s module doc), and
            // the transparent bucket's own stages never write depth, so a body standing behind a
            // transparent surface (a glass pane, e.g.) must already be in the depth buffer before
            // that surface's fragment shader decides what shows through it.
            //
            // This loop drives [`SUBMISSION_ORDER`] rather than three separate inline blocks (M4.7
            // review, mutation coverage for part 5(d) of the follow-up task): a mutation moving the
            // population group after the transparent one is now a one-array-literal change a cheap,
            // GPU-device-free test (`tests::submission_order_draws_the_population_between_the_
            // opaque_and_transparent_buckets`) catches directly, instead of only being visible in a
            // live pixel capture nothing in the test suite ever ran.
            let (opaque, transparent) = self.draw_order(prepared, camera, floors);
            for group in SUBMISSION_ORDER {
                match group {
                    SubmissionGroup::Opaque => {
                        for &index in &opaque {
                            self.draw_one(&mut pass, prepared, index)?;
                        }
                    }
                    SubmissionGroup::Population => {
                        if let Some(characters) = self.character_pass.as_ref() {
                            // M8 (A) ≙ `sub_445B70`: the body the camera is inside is not
                            // drawn. The original reads the camera for exactly this too — that
                            // function's whole body is `camera mode == 2 && mesh == dword_70E844`.
                            // п.32: тем же списком кадр не рисует НЕЗАМЕЧЕННЫХ врагов —
                            // множество одно на проход тел и теней (`Self::set_unseen_characters`).
                            characters.draw_with_hidden(
                                &mut pass,
                                &self.camera_bind_group,
                                self.hidden_character,
                                &self.unseen_characters,
                            );
                        }
                        // Shadows right after the bodies that cast them and before the transparent
                        // bucket (`level/shadow_pass.rs`'s own "Order in the frame" note): a blended
                        // ground decal reads the depth buffer everything opaque so far has written
                        // (`depth_write: false`, so a shadow never itself occludes anything), and
                        // drawing it here -- rather than after transparent, or intermixed with
                        // halos/particles -- keeps it grouped with the solid geometry it visually
                        // belongs to instead of the level's decorative effect layers.
                        if let Some(shadows) = self.shadow_pass.as_ref() {
                            shadows.draw(&mut pass, &self.camera_bind_group);
                        }
                        // The tactical hex overlay is grouped here, not after the transparent
                        // bucket -- the original's own `sub_585D60` draw call is a wholly separate
                        // legacy render pass with no documented interleaving against the 3D world's
                        // transparent geometry, so this port's own choice is to treat it as another
                        // blended ground decal alongside shadows (same depth-tested-not-written
                        // contract, drawn on top of the floor a body's shadow sits on, but still
                        // under a window pane or other transparent surface it would otherwise bleed
                        // through).
                        if let Some(grid) = self.grid_pass.as_ref() {
                            grid.draw(&mut pass, &self.camera_bind_group);
                        }
                    }
                    SubmissionGroup::Transparent => {
                        for &index in &transparent {
                            self.draw_one(&mut pass, prepared, index)?;
                        }
                    }
                }
            }
            // Halos last: they are additive, depth-tested but not depth-writing, so they must see
            // the finished depth buffer of everything solid in front of them. Their own vertex
            // data was rebuilt above, before the pass began.
            if let Some(halos) = self.halo_pass.as_ref() {
                halos.draw(&mut pass, &self.camera_bind_group);
            }
            // Particles after the solid geometry, for the same reason and with the same depth
            // rules: they are blended, depth-tested and never depth-writing, so what is in front of
            // them has to be in the depth buffer already. Their own vertices were rebuilt above.
            if let Some(particles) = self.particle_pass.as_ref() {
                particles.draw(&mut pass, &self.camera_bind_group);
            }
            // Блок D: событийные эффекты — последними из мира. Они блендятся и глубину не пишут,
            // как и всё остальное спрайтовое; вспышка взрыва обязана лечь ПОВЕРХ дыма уровня, а
            // не под ним.
            if let Some(events) = self.event_particle_pass.as_ref() {
                events.draw(&mut pass, &self.camera_bind_group);
            }
        }
        {
            // M8 block 9 `HiddenMovementScreen`'s slot 15 (`sub_474CC0`) opens with
            // `device->Clear(0, 0, D3DCLEAR_TARGET, 0x00000000, 1.0f, 0)` -- colour ZERO, over the
            // world the engine has just finished drawing. That is what `pending_curtain` is: the
            // present blit still runs its clear, but with black instead of [`CLEAR_COLOR`] and
            // WITHOUT the blit itself, so nothing of the level survives to the overlay pass below.
            // Reproducing it here rather than as a black quad in the overlay is what makes the
            // whole frame black at any window size -- the shipped backdrop is 640x480 and every
            // pixel outside it is the `Clear`'s.
            let curtain = self.pending_curtain;
            let mut pass = frame
                .encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("level present blit"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: frame.color,
                        resolve_target: None,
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
                    timestamp_writes: None,
                });
            if !curtain {
                pass.set_pipeline(&self.blit_pipeline);
                pass.set_bind_group(0, &self.blit_bind_group, &[]);
                pass.draw(0..3, 0..1);
            }
        }
        // The interface last, over the finished frame. A separate pass with `LoadOp::Load`
        // rather than another draw inside the blit pass above: the blit CLEARS its attachment, so
        // anything drawn before it would be wiped, and the overlay needs alpha blending against
        // whatever the blit just wrote.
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
                // HiDPI: the quad destinations are logical layout pixels and this pass is the
                // seam that multiplies them back to the physical framebuffer — see
                // `UiPass::set_frame`'s doc.
                frame.ui_scale(),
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
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Load,
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        depth_stencil_attachment: None,
                        occlusion_query_set: None,
                        timestamp_writes: None,
                    });
                ui.draw(&mut pass);
            }
        }
        Ok(())
    }

    /// Opaque draw indices in their existing material-grouped order, and separately the
    /// transparent bucket's indices sorted farthest-from-camera first (Task B6), after filtering
    /// both buckets by `floors`. Returned as two separate lists (rather than one
    /// concatenated list, pre-M4.6) so `render` can submit the population's own draw calls between
    /// them (`oracle/KNOWN_DIVERGENCES.md`'s M4.6 entry). `prepared.draws` is guaranteed
    /// index-parallel to `self.draws` by the `Arc::ptr_eq` identity check earlier in `render`.
    pub(super) fn draw_order(
        &self,
        prepared: &PreparedLevel,
        camera: &Camera,
        floors: FloorVisibility,
    ) -> (Vec<usize>, Vec<usize>) {
        let mut opaque = Vec::with_capacity(self.draws.len());
        let mut transparent: Vec<(usize, f32)> = Vec::new();
        let camera_position = camera.position();
        for (index, draw) in self.draws.iter().enumerate() {
            if !self.floor_visible(draw.floor, floors) {
                continue;
            }
            if draw.transparent {
                let model = Mat4::from_cols_array(&prepared.draws[index].model);
                let centroid = Vec3::from_array(prepared.draws[index].centroid);
                let world_centroid = model.transform_point3(centroid);
                transparent.push((index, world_centroid.distance_squared(camera_position)));
            } else {
                opaque.push(index);
            }
        }
        // Farthest first: every distance is a squared Euclidean norm of finite, validated
        // coordinates, so it is never NaN and `total_cmp` is exact and total here.
        transparent.sort_by(|(_, a), (_, b)| b.total_cmp(a));
        (
            opaque,
            transparent.into_iter().map(|(index, _)| index).collect(),
        )
    }

    /// Submits every stage of one draw (by index into both `self.draws` and `prepared.draws`),
    /// shared by `render`'s opaque and transparent submission loops (M4.6 factored this out so the
    /// population could be drawn between them without duplicating the per-stage pipeline/texture
    /// binding logic).
    pub(super) fn draw_one(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        prepared: &PreparedLevel,
        index: usize,
    ) -> Result<(), GpuError> {
        let draw = &self.draws[index];
        pass.set_vertex_buffer(0, draw.vertex.slice(..));
        // (сток ВЗ): индексы u32 — basis pd_5floor несёт 74272 вершины.
        pass.set_index_buffer(draw.index.slice(..), wgpu::IndexFormat::Uint32);
        // Design doc §2: one draw call per stage, in order, over the same buffers.
        for (stage_index, stage) in draw.stages.iter().enumerate() {
            // `KDR_DEBUG_LIGHTMAP_ONLY`: keep only the base stage (whose texture the
            // shaders replace with flat grey) and the `$lightmap` stages that multiply
            // against it. An additive or reflection stage on top would wash out exactly
            // the localized detail this diagnostic exists to look for.
            if self.debug_lightmap != LightmapDebug::Off
                && stage_index > 0
                && stage.pipeline_key.shader != ShaderKind::StageLightmap
            {
                continue;
            }
            // Invariant: a pipeline was built for every stage's key at create time (`keys`
            // in `create` is exactly `self.draws.iter().flat_map(|draw| draw.stages...)`).
            // Holds today; returned as a `GpuError` rather than a panic/`expect` because
            // this crate stays panic-free on data paths.
            let Some(pipeline) = self.pipelines.get(&stage.pipeline_key) else {
                return Err(GpuError::MissingPipeline {
                    draw: prepared.draws[index].name.clone(),
                });
            };
            pass.set_pipeline(pipeline);
            let texture = &self.textures[stage.texture];
            let texture_bind_group = if stage.clamp {
                &texture.clamp_bind_group
            } else {
                &texture.wrap_bind_group
            };
            pass.set_bind_group(1, texture_bind_group, &[]);
            pass.set_bind_group(2, &stage.bind_group, &[]);
            pass.draw_indexed(0..draw.indices, 0, 0..1);
        }
        Ok(())
    }

    /// [`Floor::Unassigned`] always renders. [`FloorVisibility::GroundOnly`] keeps only the
    /// level's lowest [`Floor::Numbered`] value (`self.ground_floor`) -- the original's "roof off"
    /// state -- and hides every other numbered floor. A level with no numbered floor at all (the
    /// `transient/floors` fallback path) has `ground_floor == None`, so `GroundOnly` degrades to
    /// showing nothing numbered rather than picking an arbitrary one.
    pub(super) fn floor_visible(&self, floor: Floor, floors: FloorVisibility) -> bool {
        match (floors, floor) {
            (FloorVisibility::All, _) | (_, Floor::Unassigned | Floor::Sky) => true,
            (FloorVisibility::GroundOnly, Floor::Numbered(number)) => {
                Some(number) == self.ground_floor
            }
        }
    }
}

/// Item 3 (batching/culling), measurement side. What one call to [`GpuLevel::render`] would
/// actually submit for a given camera pose and [`FloorVisibility`]: how many `draw_indexed` calls
/// go out, and how many times consecutive calls in `render`'s own submission order (opaque bucket
/// in material-grouped order, then the transparent bucket back-to-front) rebind a different
/// [`PipelineKey`] or a different base-texture bind group. This mirrors `draw_order`'s
/// bucketing/sort and `create_draw`/`pipeline_key_for_stage`'s per-stage key/texture resolution
/// exactly, but needs only a [`PreparedLevel`] -- no `wgpu::Device`, no [`GpuLevel`] -- so it can
/// run in a CPU-only test across the real 32-map corpus instead of only the handful of maps the
/// GPU-backed capture tests cover. See the M2.7 report for what this measured and why (or why not)
/// anything was built on top of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FrameSubmissionStats {
    /// [`PreparedDraw`]s that pass the `floors` filter (opaque + transparent buckets combined).
    pub visible_draws: usize,
    /// Individual `draw_indexed` calls: one per stage of each visible draw.
    pub draw_calls: usize,
    /// How many of the `draw_calls.saturating_sub(1)` consecutive pairs, in submission order, bind
    /// a different [`PipelineKey`] than the one before it.
    pub pipeline_switches: usize,
    /// How many of the same consecutive pairs bind a different base-texture bind group (texture
    /// index + wrap/clamp choice).
    pub texture_switches: usize,
}

#[must_use]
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
