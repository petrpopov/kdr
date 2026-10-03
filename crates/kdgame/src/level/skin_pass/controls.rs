//! Управление `SkinPass`: переопределения действий, стоек, предметов в руках и чтения поз.

use super::*;

impl SkinPass {
    /// The population size and, summed across every body's every piece, the total vertex count
    /// and total index count (`crate::level::gpu::GpuLevel::character_stats`'s own doc). The
    /// index-count total is what a test can use to catch an index buffer silently truncated to
    /// fewer triangles than the source `.SKIN` piece actually has: `vertices` alone cannot, since
    /// [`crate::model::skin_mesh::MeshPiece::uvs`]'s length (what `vertex_count` reports) never
    /// changes when only the INDEX list is cut short.
    #[must_use]
    pub fn stats(&self) -> (usize, usize, usize) {
        let mut vertices = 0usize;
        let mut indices = 0usize;
        for instance in &self.instances {
            for piece in &self.kinds[instance.kind].pieces {
                vertices += piece.vertex_count;
                indices += piece.index_count as usize;
            }
        }
        (self.instances.len(), vertices, indices)
    }

    /// How many bodies this pass is animating. `level/shadow_pass.rs` iterates `0..character_count()`
    /// to walk the SAME index space `Self::update` just populated, without needing its own copy of
    /// the population list.
    #[must_use]
    pub fn character_count(&self) -> usize {
        self.instances.len()
    }

    /// Где тело `index` стоит ПРЯМО СЕЙЧАС — то, что последним положил
    /// [`Self::set_transform`] (или конструктор, если тело ещё не двигалось).
    ///
    /// Существует ради `level/shadow_pass.rs`: тень проецируется на землю ПОД телом, и брать эту
    /// землю надо здесь, а не из слепка расстановки. `[ДИЗ]` В оригинале `sub_43F230` (пересборка
    /// тени) каждый раз спрашивает высоту у ландшафта под текущей точкой владельца
    /// (`sub_40E580(ландшафт, точка)`), никакого слепка времени расстановки у тени нет вовсе.
    #[must_use]
    pub fn character_position(&self, index: usize) -> Option<Vec3> {
        self.instances.get(index).map(|instance| instance.position)
    }

    /// b: overrides body `index`'s rigid position/facing -- the same two inputs
    /// [`Instance::create`] takes from [`SkinInstanceSetup::position`]/`facing_degrees` once, at
    /// construction, now settable again afterward for a body a caller (`crate::level::scene`'s own
    /// walking-body mechanism) is moving live. Out of range `index` is a silent no-op: a caller
    /// racing a body's own removal is not a case this crate's population ever produces (bodies are
    /// never removed after load), but this must not panic if it somehow did.
    ///
    /// Only the RIGID placement changes -- [`Instance::update`]'s own clip/pose state (which action
    /// is playing) is untouched, matching `crate::level::gpu::GpuLevel::set_character_transform_override`'s
    /// own doc on what this deliberately does not do.
    pub fn set_transform(&mut self, index: usize, position: Vec3, facing_degrees: f32) {
        if let Some(instance) = self.instances.get_mut(index) {
            instance.position = position;
            instance.rotation = Quat::from_rotation_z(facing_degrees.to_radians());
            instance.object_world = attachment::object_world(position, facing_degrees);
        }
    }

    /// c: requests body `index` switch to `action` right now (`Instance::request_action`'s own
    /// doc -- `sub_448B40`'s externally-triggered switch, not [`Self::update`]'s own
    /// clip-finished dispatch). `crate::level::scene::GameScene`'s one walker is the real caller,
    /// putting a body into `Action::Walk`/`Action::Run`/`Action::Turn` while it moves and back to `Action::Stay`
    /// the instant it stops. Out of range `index` is a silent no-op, same convention as
    /// [`Self::set_transform`]. The clip VARIANT is this body's own pick (`rand() % count`,
    /// `sub_44A000`) -- [`Self::set_character_action_clip`] is the variant-pinned form.
    pub fn set_character_action(&mut self, index: usize, action: Action, clock_seconds: f32) {
        if let Some(instance) = self.instances.get_mut(index) {
            let kind = &self.kinds[instance.kind];
            instance.request_action(kind, action, clock_seconds, self.anispeed, None);
        }
    }

    /// То же, что [`Self::set_character_action`], но вариант клипа приносит ВЫЗЫВАЮЩИЙ —
    /// сущности `+0x160` оригинала (`[ДИЗ 0x44A107..0x44A10E]`, выбранный клип строки), которую
    /// порт держит на стороне логики. Смерть — единственный живой вызывающий: вариант клипа смерти
    /// выбирается ОДИН РАЗ при гибели и обязан переживать пересборки, иначе труп меняет позу.
    /// Индекс за границей пула инстанс игнорирует и бросает свой жребий
    /// ([`Instance::request_action`]). Индекс за границей списка тел — молчаливое не-действие.
    pub fn set_character_action_clip(
        &mut self,
        index: usize,
        action: Action,
        clock_seconds: f32,
        clip: Option<usize>,
    ) {
        if let Some(instance) = self.instances.get_mut(index) {
            let kind = &self.kinds[instance.kind];
            instance.request_action(kind, action, clock_seconds, self.anispeed, clip);
        }
    }

    /// `R4d`: восстановить телу `index` движение, которое оно уже играло, начатое `since_clock`
    /// ([`Instance::restore_action`] — там же и три отличия от заказа смены). Зовут ровно из ветки
    /// СБОРКИ уровня, из записей реестра; вне её этому методу делать нечего. Индекс за границей —
    /// молчаливое не-действие, та же договорённость, что у [`Self::set_transform`].
    ///
    /// `fixed_clip` — вариант клипа, выбранный на стороне логики; у живых тел `None`
    /// (их вариант инстанс перебирает сам, долг KDR-34 п. 2), у трупа — индекс клипа смерти из его
    /// дома показа.
    pub fn restore_character_action(
        &mut self,
        index: usize,
        action: Action,
        since_clock: f32,
        fixed_clip: Option<usize>,
    ) {
        if let Some(instance) = self.instances.get_mut(index) {
            let kind = &self.kinds[instance.kind];
            instance.restore_action(kind, action, since_clock, fixed_clip);
        }
    }

    /// `R4d` диагностический шов: какую строку матрицы клипов тело `index` играет прямо сейчас и
    /// с какого показания часов — то же «видно применённое, а не поставленное в очередь», что у
    /// [`Self::character_stance_pools`].
    #[must_use]
    pub fn character_action(&self, index: usize) -> Option<(Action, f32)> {
        self.instances
            .get(index)
            .map(|instance| (instance.current_action, instance.clip_start_clock))
    }

    /// Диагностический шов: какой НАБОР (строка, клип внутри строки) тело `index` играет
    /// прямо сейчас — тот самый `+0x160` оригинала `[ДИЗ 0x44A107..0x44A10E]`, снятый с рендера
    /// после применения. Без него «труп играет клип смерти» и «труп не меняет позу при
    /// пересборке» нечем проверить. `None` — тела нет.
    #[must_use]
    pub fn character_clip(&self, index: usize) -> Option<(Action, usize)> {
        self.instances
            .get(index)
            .map(|instance| (instance.current_action, instance.current_clip))
    }

    /// 2026-08-14 (round 3): swaps the PROP body `index` holds in its right hand, live.
    ///
    /// ≙ what `GraphHuman`'s slot 9 (`sub_548020`) does every time it runs: it reads the body's
    /// ACTIVE item (`0x548098 push 0x305` / `0x54809F call 0x516A10`) and feeds the model name to
    /// `Person::sub_449850` (`0x548105`) [ДИЗ, `docs/audit/recon-fastaccess-hands.md` §4]. Slot `3`
    /// (the hands) is never read there at all — "what is drawn in the hand" and "what is active"
    /// are one notion in the original by construction. Until this method the port baked the prop at
    /// load and the gun stayed drawn on the body no matter what the quick-access cursor pointed at.
    ///
    /// ⛔ **Only the SOURCE of the prop changes here.** `sub_548020` also picks a HOLDING CLASS off
    /// the prototype type (`0x40` against `1`, `ThingInfo+0x14`), which the recon left as its
    /// `UNRESOLVED-4`; nothing of that is reproduced, and the body's animation column stays the
    /// load-time one ([`crate::level::scene::PopulationPlacement::weapon_class`]).
    ///
    /// `kind` indexes the SAME kind list [`SkinInstanceSetup::kind`] does. `None` means "empty
    /// hand": the prop stops being drawn, which is `sub_548020`'s own no-active-item arm. A kind
    /// with no piece geometry, and an out-of-range `index`, are silent no-ops — same convention as
    /// [`Self::set_transform`].
    ///
    /// Allocates only when the prop actually CHANGES: the per-piece staging buffers are sized by
    /// the new kind's mesh, so they cannot be reused across kinds, but a call that names the kind
    /// already held returns without touching the GPU. That matters because the scene calls this
    /// from its per-frame diff.
    pub fn set_held_kind(&mut self, device: &wgpu::Device, index: usize, kind: Option<usize>) {
        let Some(instance) = self.instances.get(index) else {
            return;
        };
        let current = instance.held.as_ref().map(|held| held.kind);
        if current == kind {
            return;
        }
        let Some(kind) = kind else {
            // The empty-handed arm: drop the prop and its buffers.
            if let Some(instance) = self.instances.get_mut(index) {
                instance.held = None;
            }
            return;
        };
        let Some(prop) = self.kinds.get_mut(kind) else {
            return;
        };
        // `create_with_idle_pools` only builds `rest` for the kinds SOMEBODY held at load; a prop
        // reached for the first time at runtime builds its own here, once, and every later body
        // holding it reuses the same geometry.
        if prop.rest.is_none() {
            prop.rest = Some(rest_vertices(&prop.mesh));
        }
        let pieces = staging_pieces(device, &prop.mesh, "held prop instance vertices");
        if let Some(instance) = self.instances.get_mut(index) {
            instance.held = Some(HeldProp {
                kind,
                pieces,
                // The next `update` decides: it is `false` until a pose with `Bip01 R Hand` places
                // it, exactly as `Instance::create` leaves a freshly built prop.
                visible: false,
            });
        }
    }

    /// Which kind body `index` is currently holding as a prop, or `None` for an empty hand.
    /// Exists so a test can see [`Self::set_held_kind`] without a framebuffer.
    #[must_use]
    pub fn held_kind(&self, index: usize) -> Option<usize> {
        self.instances
            .get(index)?
            .held
            .as_ref()
            .map(|held| held.kind)
    }

    /// Hands body `index` a different stance block's clip pools ([`StancePools`]) and
    /// re-picks whatever it is currently playing out of the new row, cross-fading over
    /// [`STANCE_BLEND_SECONDS`] — `sub_449800`, which is the ENTIRE animation side of the
    /// original's stance change (`sub_545FC0` calls nothing else). Out of range `index` is a silent
    /// no-op, same convention as [`Self::set_transform`]/[`Self::set_character_action`].
    pub fn set_character_stance_pools(
        &mut self,
        index: usize,
        pools: StancePools,
        clock_seconds: f32,
    ) {
        if let Some(instance) = self.instances.get_mut(index) {
            let kind = &self.kinds[instance.kind];
            instance.set_stance_pools(kind, pools, clock_seconds, self.anispeed);
        }
    }

    /// Из какой строки матрицы клипов тело `index` играет ПРЯМО СЕЙЧАС — ровно те семь пулов,
    /// которые ему когда-то отдал [`Self::set_character_stance_pools`] (или конструктор инстанса,
    /// если не отдавал никто).
    ///
    /// Пара к [`Self::held_kind`] и по той же причине: без этого шва «фигура играет приседные
    /// клипы» нечем проверить, а именно это и разъехалось у владельца 2026-08-19 — HUD показывал
    /// присед, фигура стояла (`docs/bugs/2026-08-19-crouch-lost-on-rebuild.md`).
    ///
    /// `None` — такого тела в проходе нет.
    #[must_use]
    pub fn character_stance_pools(&self, index: usize) -> Option<StancePools> {
        let instance = self.instances.get(index)?;
        Some(StancePools {
            stay: Arc::clone(&instance.stay_pool),
            lazy: Arc::clone(&instance.lazy_pool),
            walk: Arc::clone(&instance.walk_pool),
            run: Arc::clone(&instance.run_pool),
            turn: Arc::clone(&instance.turn_pool),
            shoot: Arc::clone(&instance.shoot_pool),
            shoot_recoil: Arc::clone(&instance.shoot_recoil_pool),
            death: Arc::clone(&instance.death_pool),
            hurt: Arc::clone(&instance.hurt_pool),
            fall: Arc::clone(&instance.fall_pool),
        })
    }

    /// World-space vertex positions of body `index`'s CURRENT pose, across every piece, in
    /// [`Instance::update`]'s own append order (piece 0's vertices, then piece 1's, ...).
    ///
    /// This exists for `level/shadow_pass.rs`'s own silhouette bound (`sub_451F10`): a shadow's
    /// world-space footprint needs the SAME per-frame deformed positions [`Self::update`] already
    /// computed and uploaded, so the shadow pass reads them back here rather than deforming the
    /// body's mesh a second time from its clip/pose state (which `Instance`/`InstancePiece` do not
    /// expose at all -- only this module drives a body's clip playback). [`SkinVertex::position`]
    /// is already documented to be world space (rotation and placement both already applied), so no
    /// further transform is needed here.
    ///
    /// # Panics
    /// If `index >= self.character_count()`. Every caller in this crate drives this with
    /// `0..character_count()`, so this is a programming-error guard, not a data-path condition.
    /// M8 (A): where one named bone of body `index` sits in the world THIS frame — the matrix
    /// the view-from-a-soldier camera (`PersonBoneCameraStrategy`) rides.
    ///
    /// `objectWorld ∘ boneMatrix`, out of the same blended pose [`Self::update`] deformed the body
    /// with, which is the arrangement `sub_444CB0` uses for the held prop and
    /// [`crate::model::attachment::bone_attachment`] already spells.
    ///
    /// `None` when: `index` is not a body; the body has not been updated yet (nothing has posed it,
    /// so there is no frame to read); or its current clip has no track for `bone`. The last case is
    /// the original's own gate too — `sub_4B7C10` refuses to attach unless `sub_444E70(mesh, name)`
    /// finds the bone, and falls back to the free camera when it does not.
    #[must_use]
    pub fn character_bone_world(&self, index: usize, bone: &str) -> Option<Mat4> {
        let instance = self.instances.get(index)?;
        let pose = instance.last_pose.as_ref()?;
        attachment::bone_attachment(instance.object_world, pose, bone)
    }

    pub fn character_world_vertices(&self, index: usize) -> impl Iterator<Item = Vec3> + '_ {
        self.instances[index].pieces.iter().flat_map(|piece| {
            piece
                .vertices
                .iter()
                .map(|vertex| Vec3::from(vertex.position))
        })
    }

    /// World-space TRIANGLES of body `index`'s current pose: the same deformed positions
    /// [`Self::character_world_vertices`] yields, but assembled through each piece's own index
    /// list, so a consumer sees the mesh's actual surface rather than a point cloud.
    ///
    /// This exists for `level/shadow_pass.rs`'s `ComplexShadow` silhouette rasterizer
    /// (`sub_43EA80`), which needs the surface's TOPOLOGY, not just its extent: its scanline fill
    /// accumulates a per-triangle winding delta along every triangle edge, and interior edges only
    /// cancel out (leaving the silhouette outline) if the triangles that share them are actually
    /// known.
    ///
    /// Yields nothing for a body whose [`Self::update`] has not run yet (an `InstancePiece`'s
    /// staging vertices start empty), and silently skips any triangle whose indices fall outside
    /// the piece's current vertex staging -- both are startup-ordering conditions rather than data
    /// errors, and neither should be a panic in a per-frame render path.
    ///
    /// # Panics
    /// If `index >= self.character_count()`, exactly as [`Self::character_world_vertices`] does.
    pub fn character_world_triangles(&self, index: usize) -> impl Iterator<Item = [Vec3; 3]> + '_ {
        let instance = &self.instances[index];
        let mesh = &self.kinds[instance.kind].mesh;
        // `Kind::pieces` (and therefore `Instance::pieces`) is built by zipping `mesh.pieces()`
        // with the kind's material list, so it is a PREFIX of `mesh.pieces()` -- zipping here
        // again re-establishes exactly that pairing without assuming the two are equal length.
        instance
            .pieces
            .iter()
            .zip(mesh.pieces())
            .flat_map(|(piece, mesh_piece)| {
                mesh_piece
                    .indices
                    .chunks_exact(3)
                    .filter_map(move |triangle| {
                        let vertex = |slot: usize| {
                            piece
                                .vertices
                                .get(triangle[slot] as usize)
                                .map(|vertex| Vec3::from(vertex.position))
                        };
                        Some([vertex(0)?, vertex(1)?, vertex(2)?])
                    })
            })
    }

    /// How many bodies carry a held prop, and the total vertex count across every one of those
    /// props' pieces (module doc's "Held item" section).
    ///
    /// Counts the ALLOCATION, not this frame's visibility: a body whose current clip has no
    /// `Bip01 R Hand` still owns its prop's staging buffers, so it still costs what this reports.
    ///
    /// The vertex total is per BODY, not per kind: it is the size of the per-body staging this
    /// feature costs, which is the number worth reporting, since the props' meshes, textures and
    /// index buffers themselves are shared per kind and cost nothing per body.
    #[must_use]
    pub fn held_prop_stats(&self) -> (usize, usize) {
        let mut bodies = 0usize;
        let mut vertices = 0usize;
        for instance in &self.instances {
            let Some(held) = instance.held.as_ref() else {
                continue;
            };
            bodies += 1;
            vertices += self.kinds[held.kind]
                .mesh
                .pieces()
                .iter()
                .map(|piece| piece.uvs.len())
                .sum::<usize>();
        }
        (bodies, vertices)
    }

    /// World-space vertex positions of body `index`'s HELD PROP, in the same per-piece append
    /// order [`Self::character_world_vertices`] uses for the body itself. Empty for a body holding
    /// nothing, and for one whose current clip has no `Bip01 R Hand` (module doc).
    ///
    /// Exists so a test can check where a prop actually landed relative to its wielder's hand
    /// without a framebuffer.
    ///
    /// # Panics
    /// If `index >= self.character_count()`, exactly as [`Self::character_world_vertices`] does.
    pub fn held_prop_world_vertices(&self, index: usize) -> impl Iterator<Item = Vec3> + '_ {
        self.instances[index]
            .held
            .as_ref()
            .filter(|held| held.visible)
            .into_iter()
            .flat_map(|held| {
                held.pieces.iter().flat_map(|piece| {
                    piece
                        .vertices
                        .iter()
                        .map(|vertex| Vec3::from(vertex.position))
                })
            })
    }
}
