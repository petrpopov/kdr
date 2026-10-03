//! Живые экземпляры прохода кожи: `Kind`, `KindPiece`, `Instance`, смена клипа и стойки.

use super::*;

/// Одна нарисованная модель лежащего предмета — буферы под rest-геометрию вида
/// (`Kind::rest`), уже переведённую в мир его матрицей, и сама матрица (`position` ×
/// поворот вокруг вертикали × масштаб, `[ДИЗ 0x40F350..0x40F632]`: поля `+0x08..+0x18`).
pub(super) struct ScatterInstance {
    pub(super) kind_key: String,
    pub(super) pieces: Vec<InstancePiece>,
}

/// One `(kind, piece)`'s shared GPU resources: the bind group (texture + sampler + alpha-test
/// uniform) and index buffer every body of this kind reuses unchanged, plus which
/// [`SkinPass::pipelines`] entry to draw it with. `vertex_count` is this piece's STATIC topology
/// vertex count (`crate::model::skin_mesh::SkinMesh::vertex_count`), used for stats reporting --
/// unlike an [`InstancePiece`]'s own staging buffer, this is meaningful even before the first
/// [`SkinPass::update`] ever runs.
pub(super) struct KindPiece {
    pub(super) pipeline_key: BlendMode,
    pub(super) bind_group: wgpu::BindGroup,
    pub(super) index: wgpu::Buffer,
    pub(super) index_count: u32,
    pub(super) vertex_count: usize,
}

/// One [`SkinKindSetup`]'s GPU resources: everything every [`Instance`] of this kind reuses.
pub(super) struct Kind {
    pub(super) mesh: Arc<SkinMesh>,
    /// Parallel to `mesh.pieces()`.
    pub(super) pieces: Vec<KindPiece>,
    /// This kind's unposed, bone-local vertices (position + uv, per piece), built once and shared
    /// by every body that HOLDS this kind as a prop -- see the module doc's "Held item" section.
    /// `None` for a kind nothing holds, so an ordinary body kind costs nothing extra.
    pub(super) rest: Option<Vec<Vec<SkinVertex>>>,
}

/// One piece's per-body vertex buffer -- the one thing that cannot be shared across bodies of the
/// same kind, since every body deforms independently.
pub(super) struct InstancePiece {
    pub(super) vertex: wgpu::Buffer,
    /// Reused every frame ([`super::particle_pass::MaterialGroup`]'s "a frame allocates nothing"
    /// convention).
    pub(super) vertices: Vec<SkinVertex>,
}

/// One body's held prop (module doc's "Held item" section): which [`Kind`] it is, and the
/// per-body world-space staging buffers its rigid transform writes into.
pub(super) struct HeldProp {
    /// Index into [`SkinPass::kinds`] -- the prop's own kind, not its holder's.
    pub(super) kind: usize,
    /// Parallel to that kind's `pieces`.
    pub(super) pieces: Vec<InstancePiece>,
    /// Whether the last [`Instance::update`] found a `Bip01 R Hand` in the body's current pose.
    /// `false` leaves the staging buffers untouched and skips the draw entirely, rather than
    /// drawing a stale (or origin-collapsed) prop -- module doc's `mor_*` case.
    pub(super) visible: bool,
}

/// One placed, animated body's runtime state: which clip it is playing, its own cross-fade/re-pick
/// RNG stream, and its per-piece vertex buffers. See the module doc's "Per-body clip re-pick and
/// cross-fade" and "Idle dispatch" sections.
pub(super) struct Instance {
    pub(super) kind: usize,
    /// The body's `Action::Stay` pool (module doc: `SkinInstanceSetup::clip_pool`, possibly the
    /// only pool this body ever has -- see [`Self::pool_for`]).
    pub(super) stay_pool: Arc<[Arc<Clip>]>,
    /// The body's `Action::Lazy` pool -- may be empty ([`IdleInstanceSetup::lazy_pool`]'s own doc).
    pub(super) lazy_pool: Arc<[Arc<Clip>]>,
    /// The body's `Action::Walk` pool (M5.5c) -- may be empty ([`IdleInstanceSetup::walk_pool`]'s
    /// own doc).
    pub(super) walk_pool: Arc<[Arc<Clip>]>,
    /// The body's `Action::Run` pool -- may be empty ([`IdleInstanceSetup::run_pool`]'s own
    /// doc).
    pub(super) run_pool: Arc<[Arc<Clip>]>,
    /// The body's `Action::Turn` pool (M5.5c) -- may be empty ([`IdleInstanceSetup::turn_pool`]'s
    /// own doc).
    pub(super) turn_pool: Arc<[Arc<Clip>]>,
    /// M13 (P1-16): the body's `Action::Shoot` pool -- may be empty.
    pub(super) shoot_pool: Arc<[Arc<Clip>]>,
    /// M13 (P1-16): the body's `Action::ShootRecoil` pool -- may be empty.
    pub(super) shoot_recoil_pool: Arc<[Arc<Clip>]>,
    /// Ранения: `Action::Hurt` pool -- may be empty ([`IdleInstanceSetup::hurt_pool`]).
    pub(super) hurt_pool: Arc<[Arc<Clip>]>,
    /// Тяжёлое ранение: `Action::Fall` pool -- may be empty ([`IdleInstanceSetup::fall_pool`]).
    pub(super) fall_pool: Arc<[Arc<Clip>]>,
    /// The body's `Action::Death` pool -- may be empty
    /// ([`IdleInstanceSetup::death_pool`]'s own doc). What a dead body freezes on.
    pub(super) death_pool: Arc<[Arc<Clip>]>,
    pub(super) rng: Lehmer,
    /// Which action's pool [`Self::current_clip`] indexes into -- always `Action::Stay` for a body
    /// built through plain [`SkinPass::create`] (module doc: those never see a non-empty
    /// `lazy_pool`, so [`crate::logic::idle::dispatch`]'s `Stay -> Lazy` roll always falls back).
    pub(super) current_action: Action,
    /// Index into `Self::pool_for(current_action)` of the clip currently (or about to start)
    /// playing.
    pub(super) current_clip: usize,
    /// `clock_seconds` at which `current_clip` began -- `Clip::sample`'s time argument is always
    /// `(clock_seconds - clip_start_clock) * anispeed` ([`SkinPass::anispeed`], the live
    /// `game.anispeed`), never raw `clock_seconds`.
    pub(super) clip_start_clock: f32,
    /// `clock_seconds` at which this body's clip-FINISHED check (module doc: "Idle dispatch") was
    /// last allowed to run -- `update` only re-evaluates whether the current clip has finished once
    /// `clock_seconds - last_dispatch_clock >= idle::UPDATE_THROTTLE_SECONDS`; sampling the CURRENT
    /// pose for rendering happens every call regardless (`Self::update`'s own split).
    pub(super) last_dispatch_clock: f32,
    /// Resolved against `pool_for(current_action)[current_clip]` -- rebuilt every time
    /// `current_clip`/`current_action` changes (module doc: a binding is only valid for the clip it
    /// was resolved against).
    pub(super) binding: BoneBinding,
    pub(super) deformed: DeformedMesh,
    /// The outgoing clip's pose, frozen at the instant of the last switch, cross-faded into the
    /// new clip's freshly sampled pose (module doc). `None` only for a body still on its very
    /// first clip (no previous pose exists to blend from yet). **Not** reset to `None` once a
    /// cross-fade completes (M4.7 review correction: a prior version of this doc comment claimed
    /// it was) -- `update`'s own blend guard (`raw_time < self.blend_duration`) already stops a
    /// finished cross-fade from being read again, and the field is simply overwritten with a fresh
    /// `Some` the next time a switch happens, so the stale value between those two points is
    /// harmless, just not `None`.
    pub(super) previous_pose: Option<Pose>,
    /// This switch's cross-fade length, in the same already-`anispeed`-scaled time domain as
    /// `Clip::sample` (`Clip::blend_duration`'s own doc). `0.0` for the very first clip (instant
    /// cut, module doc).
    pub(super) blend_duration: f32,
    pub(super) position: Vec3,
    pub(super) rotation: Quat,
    /// `sub_444CB0`'s `this+404` for this body -- the SAME placement `position`/`rotation` apply
    /// per vertex, in one matrix, so the prop and the hand holding it cannot drift apart by using
    /// two different spellings of one transform. Built by
    /// [`crate::model::attachment::object_world`] from the same two inputs `rotation`/`position`
    /// are; `tests/model_attachment.rs`'s `object_world_matches_the_skin_pass_placement_formula`
    /// is what pins the two spellings equal.
    pub(super) object_world: Mat4,
    /// Parallel to `Kind::pieces` (via `Self::kind`).
    pub(super) pieces: Vec<InstancePiece>,
    /// What this body holds in its right hand, if anything (module doc's "Held item" section).
    pub(super) held: Option<HeldProp>,
    /// M8 (A): the pose the last [`Self::update`] actually deformed with — cross-fade already
    /// applied. `None` before the first update. Read by [`SkinPass::character_bone_world`] for the
    /// view-from-a-soldier camera; nothing else needs it, and nothing may re-sample the clip to get
    /// its own copy (see the assignment site).
    pub(super) last_pose: Option<Pose>,
}

/// A body's clip switches at most this many times in one [`SkinPass::update`] call before giving up
/// and drawing whatever pose that leaves it at. Guards against a pathological (modded, never
/// shipped) zero- or near-zero-duration clip turning one frame's update into an infinite loop; every
/// shipped clip runs well over a second, so this is never reached on real data.
pub(super) const MAX_CLIP_SWITCHES_PER_UPDATE: u32 = 64;

impl KindPiece {
    pub(super) fn create(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        material_layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        indices: Vec<u16>,
        vertex_count: usize,
        material: &SkinMaterialSetup<'_>,
    ) -> Self {
        let texture = material.texture;
        let gpu_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(&format!("skin piece {}", material.name)),
            size: wgpu::Extent3d {
                width: texture.width,
                height: texture.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            // Gamma-encoded bytes kept raw, matching every other texture in this renderer.
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &gpu_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &texture.rgba,
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(texture.width * 4),
                rows_per_image: Some(texture.height),
            },
            wgpu::Extent3d {
                width: texture.width,
                height: texture.height,
                depth_or_array_layers: 1,
            },
        );
        let view = gpu_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(&format!("skin material {}", material.name)),
            contents: bytemuck::bytes_of(&MaterialUniform {
                // `-1.0` disables the test, the same convention `base_texture.wgsl`/`particles.wgsl`
                // use.
                alpha_ref: [material.alpha_test.unwrap_or(-1.0), 0.0, 0.0, 0.0],
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(&format!("skin bindings {}", material.name)),
            layout: material_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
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
        });
        let index_count = indices.len() as u32;
        let index = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(&format!("skin indices {}", material.name)),
            contents: bytemuck::cast_slice(if indices.is_empty() {
                &[0u16]
            } else {
                &indices
            }),
            usage: wgpu::BufferUsages::INDEX,
        });
        Self {
            pipeline_key: material.blend,
            bind_group,
            index,
            index_count,
            vertex_count,
        }
    }
}

impl Instance {
    /// Which pool `action` plays from (module doc's "Idle dispatch" section, M5.5c's own doc on
    /// [`IdleInstanceSetup::walk_pool`]/[`IdleInstanceSetup::run_pool`]/[`IdleInstanceSetup::turn_pool`]
    /// ): `Lazy`/`Walk`/`Run`/`Turn`/`Death` each fall back to
    /// [`Self::stay_pool`] when their own pool is empty (`Self::resolved_next_action` is what
    /// actually enforces this fallback for a NEWLY chosen action; this helper just has to agree with
    /// it for whichever action is already current). Every remaining [`Action`] is likewise
    /// defensively mapped to [`Self::stay_pool`], since this crate's dispatch/request surface cannot
    /// make `current_action` anything else.
    pub(super) fn pool_for(&self, action: Action) -> &Arc<[Arc<Clip>]> {
        match action {
            Action::Lazy if !self.lazy_pool.is_empty() => &self.lazy_pool,
            Action::Walk if !self.walk_pool.is_empty() => &self.walk_pool,
            Action::Run if !self.run_pool.is_empty() => &self.run_pool,
            Action::Turn if !self.turn_pool.is_empty() => &self.turn_pool,
            Action::Shoot if !self.shoot_pool.is_empty() => &self.shoot_pool,
            Action::ShootRecoil if !self.shoot_recoil_pool.is_empty() => &self.shoot_recoil_pool,
            // Ранения: строка `Hurt`/`Fall` матрицы — тот же закон «своя ячейка прежде
            // защитного `Stay`» (симптом владельца «фигурка не качается при попадании»).
            Action::Hurt if !self.hurt_pool.is_empty() => &self.hurt_pool,
            Action::Fall if !self.fall_pool.is_empty() => &self.fall_pool,
            // `Death` is action index 7 of the clip matrix -- one of the 17 positional
            // action rows the cell tokenizer walks (`sub_446FC0`), i.e. bit `0x80` in the action
            // mask. A dead body PLAYS its death row; only an empty cell falls back to `Stay` (the
            // recorded degradation -- `Self::resolved_next_action`'s own doc).
            Action::Death if !self.death_pool.is_empty() => &self.death_pool,
            _ => &self.stay_pool,
        }
    }

    /// Applies the module doc's "empty `Lazy` cell" fallback (M5.5c: now shared by `Walk`/`Turn`
    /// too) to a freshly requested/[`idle::dispatch`]ed action: an action whose OWN pool is empty
    /// becomes `Stay` instead, so `current_action`/`current_clip` are always resolved against a
    /// pool that actually has that clip in it. `Stay` itself is never empty for a real body
    /// ([`crate::level::gpu::GpuError::EmptyClipPool`]'s own validation gate), so this always
    /// terminates in one step, never needing to chase a second fallback.
    ///
    /// `Death` is in the same "own cell first" list, NOT in the defensive `_ => false`
    /// arm. That placement is the whole point of the row: a body whose death cell resolved clips
    /// keeps playing them. A genuinely EMPTY death cell resolves to `Stay` here -- the port's
    /// fallback for the original's own empty-cell exit (`sub_44A000` leaves with the clip counter
    /// at zero and plays nothing; the shipped `Suit` block's blank `Death` string is that case).
    /// `oracle/KNOWN_DIVERGENCES.md` records the divergence: the port then freezes on a standing
    /// idle clip where the original would freeze on the pose the body was caught in.
    pub(super) fn resolved_next_action(&self, action: Action) -> Action {
        let empty = match action {
            Action::Lazy => self.lazy_pool.is_empty(),
            Action::Walk => self.walk_pool.is_empty(),
            Action::Run => self.run_pool.is_empty(),
            Action::Turn => self.turn_pool.is_empty(),
            Action::Shoot => self.shoot_pool.is_empty(),
            Action::ShootRecoil => self.shoot_recoil_pool.is_empty(),
            // Ранения: свой пул прежде защитного `Stay` ([`Self::pool_for`]).
            Action::Hurt => self.hurt_pool.is_empty(),
            Action::Fall => self.fall_pool.is_empty(),
            Action::Death => self.death_pool.is_empty(),
            _ => false,
        };
        if empty {
            Action::Stay
        } else {
            action
        }
    }

    /// `sub_448B40`: an EXTERNALLY requested action change (M5.5c) -- as opposed to
    /// [`Self::update`]'s own internal `sub_443880` dispatch, which only ever runs once the CURRENT
    /// clip has finished, `request_action` can interrupt a clip mid-playback. This is what
    /// [`crate::level::scene::GameScene`]'s one walker uses to put a body into `Action::Walk`/
    /// `Action::Run`/`Action::Turn` the instant it starts moving/turning, and back to `Action::Stay`
    /// the instant it stops (`crate::logic::movement::action_for`'s own doc) -- nothing else in this
    /// crate ever calls this with `Walk`/`Run`/`Turn` today, so this is also the first live
    /// exerciser of [`idle::should_restart`]/[`idle::requested_blend_seconds`]'s `Walk`/`Run`/`Turn`
    /// arms. Which of `Walk` and `Run` arrives is the walking body's own live gait (
    /// `crate::level::scene::PopulationPlacement::gait`).
    ///
    /// A no-op (module doc's `sub_448B40`'s own early exit, [`idle::should_restart`]) when
    /// `requested` (after [`Self::resolved_next_action`]'s empty-pool fallback) is already
    /// `current_action` and that action is not in [`idle::RETRIGGERABLE_MASK`] -- so calling this
    /// with `Action::Walk` every frame while a body is walking does not restart the clip every
    /// frame, only on the FIRST call after some other action was current.
    ///
    /// When it DOES switch, the OUTGOING half of the cross-fade is whatever pose is on screen AT
    /// THIS INSTANT (`clock_seconds`), not necessarily the outgoing clip's own last frame the way
    /// [`Self::update`]'s auto-dispatch freezes it -- `sub_448B40` can interrupt a clip that has not
    /// finished at all (a body starting to walk mid-`Stay`), so there is no "last frame" to freeze
    /// yet; sampling the CURRENT instant is the direct generalization of `Self::update`'s own freeze
    /// (which is exactly this, evaluated at `raw_time == duration`).
    ///
    /// `fixed_clip` carries the clip VARIANT the CALLER already chose, so a re-request of
    /// the same action (or a rebuild in between) replays the SAME variant instead of drawing a new
    /// one. `None` keeps the original's own pick -- `rand() % count` off the caller's roll
    /// (`sub_44A000`). An out-of-range index is ignored in favour of the random pick rather than
    /// trusted: a caller handing an index from a DIFFERENT pool (the empty-death-cell fallback
    /// above) must not panic the render path.
    pub(super) fn request_action(
        &mut self,
        kind: &Kind,
        requested: Action,
        clock_seconds: f32,
        anispeed: f32,
        fixed_clip: Option<usize>,
    ) {
        let resolved = self.resolved_next_action(requested);
        if !idle::should_restart(self.current_action, resolved) {
            return;
        }
        let current_pool = self.pool_for(self.current_action);
        let current_duration = current_pool[self.current_clip].duration();
        let raw_time = (clock_seconds - self.clip_start_clock) * anispeed;
        let time = raw_time.clamp(0.0, current_duration.max(0.0));
        let outgoing_pose = current_pool[self.current_clip].sample(time);

        self.current_action = resolved;
        let next_pool = Arc::clone(self.pool_for(resolved));
        let clip_count = u32::try_from(next_pool.len()).unwrap_or(u32::MAX);
        self.current_clip = fixed_clip
            .filter(|&clip| clip < next_pool.len())
            .unwrap_or_else(|| self.rng.next_below(clip_count) as usize);
        self.clip_start_clock = clock_seconds;
        self.previous_pose = Some(outgoing_pose);
        self.blend_duration =
            next_pool[self.current_clip].blend_duration(idle::requested_blend_seconds(resolved));
        // A binding only stays valid for the clip it was resolved against (module doc, same
        // reasoning as `Self::update`'s own auto-dispatch rebind).
        let rebind_pose = next_pool[self.current_clip].sample(0.0);
        self.binding = kind.mesh.bind_to(&rebind_pose);
    }

    /// **`R4d`: поставить тело на движение, которое оно УЖЕ играет, начатое `since_clock`** —
    /// не заказ смены ([`Self::request_action`]), а восстановление проекции после пересборки
    /// уровня.
    ///
    /// Отличий от заказа три, и все три следуют из того, что пересборка — не событие мира:
    ///
    /// 1. **Гейта раннего выхода нет** ([`idle::should_restart`]): у только что собранного инстанса
    ///    состояние взято из слепка загрузки, и совпадение строк ничего не значит — фазу всё равно
    ///    надо вернуть.
    /// 2. **Кросс-фейда нет** (`previous_pose = None`, `blend_duration = 0.0`): смешивать не с чем,
    ///    прошлой позы у нового инстанса не существует.
    /// 3. **Отсчёт клипа берётся снаружи**, а не с текущих часов: тем и держится «клип
    ///    продолжается, а не начинается заново».
    ///
    /// ⚠️ **Вариант клипа внутри строки перевыбирается здесь, а не приходит снаружи.** У оригинала
    /// он лежит на сущности (`+0x160`, `[ДИЗ 0x44A107..0x44A10E]`) и катается там же, в коде
    /// сущности (`sub_44A000`); у порта катает его инстанс, из своего потока
    /// ([`Instance::rng`]) — расхождение записано в `crates/kdgame/oracle/KNOWN_DIVERGENCES.md`.
    ///
    /// **исключение: `fixed_clip` приносит вариант снаружи** — ровно тот `+0x160`
    /// оригинала, только носит его у порта сторона ЛОГИКИ (у трупа — дом показа
    /// [`crate::level::scene::GameScene::CorpseDisplay`]). Смерть выбирает клип один раз
    /// (`rand() % счёт` того же `sub_44A000`), и труп обязан застывать на нём через ЛЮБОЕ число
    /// пересборок, иначе мёртвая фигура меняет позу смерти при каждом переезде автобуса. Вне
    /// диапазона — тот же защитный случайный выбор, что у [`Self::request_action`]. Для ЖИВЫХ тел
    /// приходит `None`: их перевыбор при пересборке остаётся записанным долгом KDR-34 п. 2.
    pub(super) fn restore_action(
        &mut self,
        kind: &Kind,
        action: Action,
        since_clock: f32,
        fixed_clip: Option<usize>,
    ) {
        let resolved = self.resolved_next_action(action);
        self.current_action = resolved;
        let pool = Arc::clone(self.pool_for(resolved));
        let clip_count = u32::try_from(pool.len()).unwrap_or(u32::MAX);
        self.current_clip = fixed_clip
            .filter(|&clip| clip < pool.len())
            .unwrap_or_else(|| self.rng.next_below(clip_count) as usize);
        self.clip_start_clock = since_clock;
        self.previous_pose = None;
        self.blend_duration = 0.0;
        let rebind_pose = pool[self.current_clip].sample(0.0);
        self.binding = kind.mesh.bind_to(&rebind_pose);
    }

    /// `sub_449800`: swap this body's whole clip-matrix ROW (its stance block) and re-pick the
    /// action it is already playing out of the new row, cross-fading from the pose on screen RIGHT
    /// NOW over [`STANCE_BLEND_SECONDS`].
    ///
    /// ```text
    /// sub_449800(person, mask, a3):
    ///     person[336] = BitScanForward(mask)          // the stance index -- i.e. the matrix row
    ///     vtable+116(this, rand(), a3, 0x3F000000)    // = setAnimation(rand(), a3, 0.5f)
    /// ```
    ///
    /// Three details this reproduces literally rather than approximating:
    ///
    /// * **The clip is RE-PICKED, not carried over.** `sub_44A000` takes the caller's random value
    ///   and does `rand() % count` against the NEW row's own count (recon note `0x44A000`), so a
    ///   body crouching mid-`Stay` does not keep clip 2 of the old row, it draws a fresh one.
    /// * **The blend is a flat `0.5 f`**, not [`idle::requested_blend_seconds`]'s per-action table
    ///   — `sub_449800` passes the constant itself. Still capped by the incoming clip's own
    ///   duration, exactly as every other blend in this module is
    ///   ([`crate::model::pose::Clip::blend_duration`]).
    /// * **The ACTION does not change.** A crouching body that was walking keeps walking, out of
    ///   the `Sit` block's `Walk` cell — the original never touches `Person+86` (the action mask)
    ///   here at all. [`Self::resolved_next_action`] is still applied, because the new row's cell
    ///   for that action may be blank where the old one was not (`civilian.txt`'s whole `Sit`
    ///   block is; measured), and this module's invariant is that `current_clip` always indexes a
    ///   pool that has it.
    pub(super) fn set_stance_pools(
        &mut self,
        kind: &Kind,
        pools: StancePools,
        clock_seconds: f32,
        anispeed: f32,
    ) {
        // Sample what is on screen at this instant, BEFORE the pools move under us -- the same
        // "the outgoing half is the current pose, not the outgoing clip's last frame" reasoning
        // `Self::request_action` already documents for an interrupted clip.
        let current_pool = self.pool_for(self.current_action);
        let current_duration = current_pool[self.current_clip].duration();
        let raw_time = (clock_seconds - self.clip_start_clock) * anispeed;
        let time = raw_time.clamp(0.0, current_duration.max(0.0));
        let outgoing_pose = current_pool[self.current_clip].sample(time);

        let StancePools {
            stay,
            lazy,
            walk,
            run,
            turn,
            shoot,
            shoot_recoil,
            death,
            hurt,
            fall,
        } = pools;
        self.stay_pool = stay;
        self.lazy_pool = lazy;
        self.walk_pool = walk;
        self.run_pool = run;
        self.turn_pool = turn;
        self.shoot_pool = shoot;
        self.shoot_recoil_pool = shoot_recoil;
        self.death_pool = death;
        self.hurt_pool = hurt;
        self.fall_pool = fall;

        self.current_action = self.resolved_next_action(self.current_action);
        let next_pool = Arc::clone(self.pool_for(self.current_action));
        let clip_count = u32::try_from(next_pool.len()).unwrap_or(u32::MAX);
        self.current_clip = self.rng.next_below(clip_count) as usize;
        self.clip_start_clock = clock_seconds;
        self.previous_pose = Some(outgoing_pose);
        self.blend_duration = next_pool[self.current_clip].blend_duration(STANCE_BLEND_SECONDS);
        // A binding only stays valid for the clip it was resolved against (module doc).
        let rebind_pose = next_pool[self.current_clip].sample(0.0);
        self.binding = kind.mesh.bind_to(&rebind_pose);
    }

    /// Picks this body's very first clip (uniformly, from its own seeded stream -- module doc),
    /// always from [`Action::Stay`] (the default idle action), and allocates its per-piece vertex
    /// buffers. The first clip never blends: there is no previous pose to blend from
    /// (`blend_duration: 0.0`, `previous_pose: None`).
    pub(super) fn create(
        device: &wgpu::Device,
        kind: &Kind,
        held_kind: Option<(usize, &Kind)>,
        setup: IdleInstanceSetup,
    ) -> Self {
        let IdleInstanceSetup {
            base,
            lazy_pool,
            walk_pool,
            run_pool,
            turn_pool,
            shoot_pool,
            shoot_recoil_pool,
            hurt_pool,
            fall_pool,
            death_pool,
            held_kind: _,
        } = setup;
        let mut rng = Lehmer::new(base.rng_seed);
        let clip_count = u32::try_from(base.clip_pool.len()).unwrap_or(u32::MAX);
        let current_clip = rng.next_below(clip_count) as usize;
        // `time_seconds = 0.0`: only bone NAMES matter for a binding (module doc), so any pose
        // sampled from this clip resolves the identical binding.
        let initial_pose = base.clip_pool[current_clip].sample(0.0);
        let binding = kind.mesh.bind_to(&initial_pose);
        let deformed = DeformedMesh::for_mesh(&kind.mesh);

        let pieces = staging_pieces(device, &kind.mesh, "skin instance vertices");
        // Only a kind whose `rest` geometry was actually built gets a prop -- `create_with_idle_pools`
        // fills that in for exactly the kinds some instance holds, so a `None` here would mean the
        // two loops disagreed, and drawing nothing is the safe reading of that.
        let held = held_kind.and_then(|(index, prop)| {
            prop.rest.as_ref()?;
            Some(HeldProp {
                kind: index,
                pieces: staging_pieces(device, &prop.mesh, "held prop instance vertices"),
                visible: false,
            })
        });

        Self {
            kind: base.kind,
            stay_pool: base.clip_pool,
            lazy_pool,
            walk_pool,
            run_pool,
            turn_pool,
            shoot_pool,
            shoot_recoil_pool,
            hurt_pool,
            fall_pool,
            death_pool,
            rng,
            current_action: Action::Stay,
            current_clip,
            clip_start_clock: 0.0,
            last_dispatch_clock: 0.0,
            binding,
            deformed,
            previous_pose: None,
            blend_duration: 0.0,
            position: Vec3::from(base.position),
            rotation: Quat::from_rotation_z(base.facing_degrees.to_radians()),
            object_world: attachment::object_world(Vec3::from(base.position), base.facing_degrees),
            pieces,
            held,
            last_pose: None,
        }
    }

    /// Advances this body's clip-switch/cross-fade state to `clock_seconds` (module doc), then
    /// re-deforms and re-uploads it. Splits into two halves, per the module doc's "Idle dispatch"
    /// section: the throttled half decides whether the current clip has finished and, if so, what
    /// plays next (at most every [`idle::UPDATE_THROTTLE_SECONDS`], jittered per body); the
    /// unthrottled half samples/blends/uploads the CURRENT pose every single call regardless, so a
    /// still-playing clip always animates smoothly even between two dispatch checks.
    pub(super) fn update(
        &mut self,
        queue: &wgpu::Queue,
        kind: &Kind,
        held_kind: Option<&Kind>,
        clock_seconds: f32,
        anispeed: f32,
    ) {
        if clock_seconds - self.last_dispatch_clock >= idle::UPDATE_THROTTLE_SECONDS {
            self.last_dispatch_clock = clock_seconds + idle::throttle_jitter_seconds(&mut self.rng);
            // `sub_44A000`/`sub_443880`: when the current clip finishes, freeze its last pose and
            // ask `crate::logic::idle::dispatch` what plays next (module doc). Bounded so a
            // pathological (never-shipped) zero-duration clip, or a dispatch loop that never
            // stabilizes, cannot spin this into an infinite loop.
            for _ in 0..MAX_CLIP_SWITCHES_PER_UPDATE {
                let pool = Arc::clone(self.pool_for(self.current_action));
                let duration = pool[self.current_clip].duration();
                let raw_time = (clock_seconds - self.clip_start_clock) * anispeed;
                if duration <= 0.0 || raw_time < duration {
                    break;
                }
                let finished_pose = pool[self.current_clip].sample(duration);
                let outcome = idle::dispatch(self.current_action, &mut self.rng);
                let (next_action, blend_seconds) = match outcome {
                    DispatchOutcome::Switch { action } => {
                        let action = self.resolved_next_action(action);
                        (action, idle::requested_blend_seconds(action))
                    }
                    DispatchOutcome::Reroll => {
                        (self.current_action, idle::LOOP_REROLL_BLEND_SECONDS)
                    }
                    // Module doc: not reachable through this crate's dispatch table today (nothing
                    // ever sets `current_action` to a combat action) -- kept as a real branch,
                    // matching `crate::logic::idle::DispatchOutcome::Freeze`'s own doc, rather than
                    // assumed unreachable, since M5 will make it reachable.
                    DispatchOutcome::Freeze => break,
                };
                self.current_action = next_action;
                let next_pool = Arc::clone(self.pool_for(next_action));
                let clip_count = u32::try_from(next_pool.len()).unwrap_or(u32::MAX);
                self.current_clip = self.rng.next_below(clip_count) as usize;
                // Advance the reference point by the finished clip's own (already-scaled)
                // duration, converted back to the clock's own unscaled seconds, so `raw_time` above
                // is recomputed against the NEW clip's start on the next loop iteration.
                self.clip_start_clock += duration / anispeed;
                self.previous_pose = Some(finished_pose);
                self.blend_duration = next_pool[self.current_clip].blend_duration(blend_seconds);
                // A binding only stays valid for the clip it was resolved against (module doc) --
                // the new clip may not share the outgoing one's exact bone list/order.
                let rebind_pose = next_pool[self.current_clip].sample(0.0);
                self.binding = kind.mesh.bind_to(&rebind_pose);
            }
        }
        let pool = self.pool_for(self.current_action);
        let duration = pool[self.current_clip].duration();
        let raw_time = (clock_seconds - self.clip_start_clock) * anispeed;
        let time = raw_time.clamp(0.0, duration.max(0.0));
        let pose = pool[self.current_clip].sample(time);
        let final_pose = match &self.previous_pose {
            Some(previous) if self.blend_duration > 0.0 && raw_time < self.blend_duration => {
                let weight = (raw_time / self.blend_duration).clamp(0.0, 1.0);
                pose.blend_from(previous, weight)
            }
            _ => pose,
        };
        kind.mesh
            .deform(&final_pose, &self.binding, &mut self.deformed);
        for (piece_index, (kind_piece, instance_piece)) in
            kind.pieces.iter().zip(self.pieces.iter_mut()).enumerate()
        {
            let positions = self.deformed.piece(piece_index);
            let uvs = &kind.mesh.pieces()[piece_index].uvs;
            instance_piece.vertices.clear();
            for (position, uv) in positions.iter().zip(uvs) {
                let world = self.rotation * *position + self.position;
                instance_piece.vertices.push(SkinVertex {
                    position: world.to_array(),
                    uv: *uv,
                });
            }
            queue.write_buffer(
                &instance_piece.vertex,
                0,
                bytemuck::cast_slice(&instance_piece.vertices),
            );
            debug_assert_eq!(kind_piece.vertex_count, instance_piece.vertices.len());
        }
        self.update_held(queue, held_kind, &final_pose);
        // M8 (A): the SAME blended pose the vertices were deformed with, kept for
        // [`SkinPass::character_bone_world`]. The view-from-a-soldier camera
        // (`PersonBoneCameraStrategy`) rides a bone of the body's live pose, and re-sampling the
        // clip for it would put the camera one cross-fade away from the head it is supposed to be
        // inside -- the same reason `update_held` takes the pose as an argument.
        self.last_pose = Some(final_pose);
    }

    /// Places this body's held prop for the frame `update` just posed it for (module doc's "Held
    /// item" section): `sub_444CB0`'s `world = objWorld ∘ boneMatrix ∘ localPoint`, with the bone
    /// matrix read out of the SAME blended pose the body's own vertices were deformed with.
    ///
    /// `pose` deliberately comes in as an argument rather than being re-sampled here: a prop placed
    /// off a second, independently sampled pose would lag or lead the hand holding it by exactly
    /// one cross-fade.
    pub(super) fn update_held(
        &mut self,
        queue: &wgpu::Queue,
        held_kind: Option<&Kind>,
        pose: &Pose,
    ) {
        let (Some(held), Some(prop)) = (self.held.as_mut(), held_kind) else {
            return;
        };
        let Some(rest) = prop.rest.as_ref() else {
            return;
        };
        // `None` = this body's current clip has no `Bip01 R Hand` track at all (module doc's
        // `mor_*` case): draw nothing this frame rather than collapsing the prop onto the origin.
        let Some(world) = attachment::held_item_world(self.object_world, pose) else {
            held.visible = false;
            return;
        };
        held.visible = true;
        for (piece, local) in held.pieces.iter_mut().zip(rest) {
            piece.vertices.clear();
            for vertex in local {
                piece.vertices.push(SkinVertex {
                    position: world
                        .transform_point3(Vec3::from(vertex.position))
                        .to_array(),
                    uv: vertex.uv,
                });
            }
            queue.write_buffer(&piece.vertex, 0, bytemuck::cast_slice(&piece.vertices));
        }
    }
}
