//! Входные описания прохода кожи: вершина, материал, виды, экземпляры, пулы стоек, ресурсы.

use super::*;

/// The cross-fade a STANCE change plays, in clip seconds — `sub_449800`'s own literal
/// `0x3F000000` (= `0.5f`) fourth argument to `setAnimation`, read straight off the decompilation
/// (recon note `0x545FC0`). Deliberately NOT [`idle::requested_blend_seconds`]'s per-action table:
/// the original hardcodes this one constant for every stance change of every action, and there is
/// no transition CLIP at all — this half-second blend is the whole of the animation.
pub const STANCE_BLEND_SECONDS: f32 = 0.5;

/// One vertex of a skinned body's deformed mesh. Position is already in world space
/// ([`Instance::update`] applies the body's rotation and placement); there is no color attribute
/// (see the module doc's "no lighting" section).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct SkinVertex {
    pub position: [f32; 3],
    pub uv: [f32; 2],
}

/// Matches `skin.wgsl`'s `MaterialUniform`: `x` is the alpha-test threshold, the rest is padding
/// to the 16-byte uniform minimum (same convention as `particles.wgsl`'s own `MaterialUniform`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub(super) struct MaterialUniform {
    pub(super) alpha_ref: [f32; 4],
}

/// One `.SKIN` piece's material, already reduced to GPU terms by the caller -- this module never
/// has to know how `blendfunc`/`alphaFunc` are spelled in a `.shader` file.
pub struct SkinMaterialSetup<'a> {
    /// Only used to label the GPU objects, so a validation message names the piece a human can
    /// look up in `Shaders.sys/units.shader`.
    pub name: &'a str,
    /// The piece's base-stage texture, already decoded to RGBA8.
    pub texture: &'a DecodedTexture,
    /// From the material's own `blendfunc`, in the SAME un-resolved form the level's own stage
    /// pipelines key on (`crate::level::gpu::pipeline_blend`/`blend_state`) -- kept un-resolved
    /// (rather than an already-built `wgpu::BlendState`, M4.5's shape) so [`SkinPass::create`] can
    /// use it directly as a pipeline-dedup key (`BlendMode` is `Hash`/`Eq`; a `wgpu::BlendState`
    /// is neither).
    pub blend: BlendMode,
    /// `alphaFunc`'s threshold in "keep when `alpha > threshold`" form.
    pub alpha_test: Option<f32>,
}

/// One [`super::gpu::CharacterKind`], reduced to GPU terms.
pub struct SkinKindSetup<'a> {
    pub mesh: Arc<SkinMesh>,
    /// Parallel to `mesh.pieces()`.
    pub materials: Vec<SkinMaterialSetup<'a>>,
}

/// One [`super::gpu::PlacedCharacterInstance`], reduced to GPU terms. Frozen at exactly this shape
/// (this crate's shadow/mutation test fixtures construct it by field-literal, so no field can be
/// added or renamed here without breaking them): `clip_pool` is the body's default-action pool
/// (`Action::Stay` for anything built through [`SkinPass::create_with_idle_pools`]; still just "the
/// one pool" for anything built through plain [`SkinPass::create`] -- module doc).
pub struct SkinInstanceSetup {
    /// Index into the `kinds` slice [`SkinPass::create`] was given.
    pub kind: usize,
    pub clip_pool: Arc<[Arc<Clip>]>,
    pub position: [f32; 3],
    pub facing_degrees: f32,
    pub rng_seed: u32,
}

/// [`SkinInstanceSetup`] plus the ONE extra idle-dispatch input it does not carry (module doc): the
/// body's separate `Action::Lazy` pool. A new, additive struct rather than a new field on
/// [`SkinInstanceSetup`] itself, precisely so that struct's shape stays frozen.
pub struct IdleInstanceSetup {
    pub base: SkinInstanceSetup,
    /// May be empty (module doc: a species whose `Lazy` cell is blank in the data never actually
    /// enters `Lazy`, falling back to `Stay` instead of picking from nothing).
    pub lazy_pool: Arc<[Arc<Clip>]>,
    /// C (`crate::logic::movement`'s own module doc): the body's `(SimpleStand, class, Walk)`
    /// cell -- what [`Instance::request_action`] switches into while
    /// `crate::level::scene::GameScene`'s one walker (`ActiveMovement`) is in
    /// [`crate::logic::movement::Progress::Walking`]. May be empty; a body sent walking with an
    /// empty pool here falls back to [`Action::Stay`] the same way an empty `lazy_pool` falls back
    /// for `Action::Lazy` (`Self::resolved_next_action`'s own doc) -- in practice this never
    /// happens for a body actually walking, since `crate::level::scene::start_move_to_cursor`
    /// refuses to move a body whose own `PopulationPlacement::walk_speed` is `None`, which is
    /// itself derived from this SAME pool being non-empty (`crate::level::scene::load_population`'s
    /// own `walk_speed` computation).
    pub walk_pool: Arc<[Arc<Clip>]>,
    /// The body's `(SimpleStand, class, Run)` cell -- the SAME thing `walk_pool` is, one row
    /// down the species matrix, entered whenever the walker's own
    /// `crate::level::scene::PopulationPlacement::gait` is `crate::logic::movepoints::Gait::Run`
    /// (`crate::logic::movement::action_for`'s own table; the original picks the row by mask, `8`
    /// for `Walk` and `0x100` for `Run`, recon note `0x5476B0`). May be empty and often IS -- 10 of
    /// the 37 shipped species carry no `Run` clips at all -- but a body whose pool is empty can
    /// never be RUNNING either: that is exactly the case
    /// `crate::logic::movepoints::can_run` vetoes at load time, so the `Stay` fallback below is a
    /// defensive backstop here rather than a reachable path.
    pub run_pool: Arc<[Arc<Clip>]>,
    /// c: the body's `(SimpleStand, class, Turn)` cell -- what [`Instance::request_action`]
    /// switches into while the same walker is turning in place before its first step
    /// ([`crate::logic::movement::Progress::Turning`]). May be empty, with the same Stay fallback
    /// as `walk_pool` -- UNLIKE `walk_pool` this one is not gated by anything at the call site, so
    /// an empty `Turn` cell (never observed on the shipped corpus, but not structurally impossible)
    /// is a real, exercised fallback path, not a defensive one.
    pub turn_pool: Arc<[Arc<Clip>]>,
    /// M13 (P1-16): the body's `(SimpleStand, class, Shoot)` cell -- the row `ShootActivity` plays
    /// as it brings the weapon up (anim code `12`,
    /// `crate::logic::shoot_activity::anim_action`'s own disassembled table). May be empty; a body
    /// whose cell is blank falls back to `Stay` like every other pool here.
    pub shoot_pool: Arc<[Arc<Clip>]>,
    /// M13 (P1-16): the `(SimpleStand, class, Shoot Recoil)` cell -- **the shot itself**, anim code
    /// `13`, played once per bullet of the burst.
    ///
    /// This is the pool whose absence was the user-visible bug: nothing in the port ever asked for
    /// it, so a body that fired stood perfectly still and the player could not tell who had shot.
    pub shoot_recoil_pool: Arc<[Arc<Clip>]>,
    /// Ранения (anim code `4`, `crate::logic::shoot_activity::anim_action`): строка `Hurt`
    /// матрицы (`st_hurt_f/r/a_01..06` в данных). Клип, который повреждатель (`sub_584D60`)
    /// заказывает жертве ПОВЕРХ текущего движения, — «фигурка качается»
    /// (`GameScene::apply_bullet_arrival`'s hit clip). May be empty: приседные блоки шипнутых
    /// видов несут `-`; пустой пул fallback'ится в `Stay`, как все соседние.
    pub hurt_pool: Arc<[Arc<Clip>]>,
    /// Тяжёлое ранение (anim code `7` → строка `Fall`, `f_st_fall`): тот же повреждатель при
    /// сумме физ. слотов урона более 40 (`damage::hit_reaction`). May be empty, как сосед.
    pub fall_pool: Arc<[Arc<Clip>]>,
    /// The body's `(stance, class, Death)` cell -- the row the death strategy plays as the
    /// body's LAST animation order (`crate::level::scene::GameScene::lay_corpse`'s own doc). May be
    /// empty: the shipped data does leave death cells blank in some stance blocks (the whole `Suit`
    /// block carries an empty `Death` string, measured), and an empty pool falls back to `Stay`
    /// exactly like every other pool here -- a recorded degradation, not an invented row.
    pub death_pool: Arc<[Arc<Clip>]>,
    /// Index into the SAME `kinds` slice [`SkinInstanceSetup::kind`] indexes, naming the prop this
    /// body holds in its right hand (M4 phase B, module doc's "Held item" section). `None` for
    /// empty hands, for an unresolvable item, and for every `tech.txt` body.
    ///
    /// A prop is an ordinary kind — same `.SKIN` reader, same `units.shader` material path, same
    /// per-`(kind, piece)` bind group and index buffer — so two bodies carrying the same weapon,
    /// and a body whose weapon skin is also somebody's body skin, all share one entry.
    pub held_kind: Option<usize>,
}

/// The five clip pools ONE stance block of a body's `species/*.txt` resolves to — exactly
/// [`IdleInstanceSetup`]'s own five, extracted so a live stance change
/// (`crate::level::scene::GameScene::set_stance`, the original's `sub_545FC0` -> `sub_449800`) can
/// hand a body a whole different matrix ROW without rebuilding the body.
///
/// **This IS what `sub_449800` does.** Stance lives at `Person+336` and is nothing but an index
/// into the clip matrix (`count[136*stance + 8*action + class]`, `clips[1360*stance + ...]`, recon
/// note `0x449800`): changing it changes which clips every action resolves to, and nothing else.
/// The port has no single flat matrix — it resolves and loads each cell's pool at level load — so
/// "change the stance index" becomes "swap the resolved pools", which is the same operation on the
/// same data.
///
/// `stay` must be non-empty: it is every other action's fallback ([`Instance::pool_for`]), and
/// `crate::level::gpu::GpuError::EmptyClipPool` already validates that invariant at build time.
/// `crate::level::scene`'s crouch resolver keeps it by falling back to the body's STANDING `Stay`
/// pool when a species leaves its whole `Sit` block blank (`civilian.txt` does; measured).
#[derive(Clone)]
pub struct StancePools {
    pub stay: Arc<[Arc<Clip>]>,
    pub lazy: Arc<[Arc<Clip>]>,
    pub walk: Arc<[Arc<Clip>]>,
    pub run: Arc<[Arc<Clip>]>,
    pub turn: Arc<[Arc<Clip>]>,
    /// M13 (P1-16): the `Shoot` row -- see [`IdleInstanceSetup::shoot_pool`].
    pub shoot: Arc<[Arc<Clip>]>,
    /// M13 (P1-16): the `Shoot Recoil` row -- see [`IdleInstanceSetup::shoot_recoil_pool`].
    pub shoot_recoil: Arc<[Arc<Clip>]>,
    /// The `Death` row -- see [`IdleInstanceSetup::death_pool`]. The cell the death
    /// strategy's last order plays from; unlike `stay` it MAY be empty (whole stance blocks ship a
    /// blank `Death` string), and an empty row falls back to `Stay` -- see
    /// [`Instance::resolved_next_action`]'s own doc for why that is a recorded degradation rather
    /// than the original's own behaviour.
    pub death: Arc<[Arc<Clip>]>,
    /// Ранения: строка `Hurt` ([`IdleInstanceSetup::hurt_pool`]). May be empty (приседные
    /// блоки шипнутых видов несут `-`), fallback в `Stay` — записанная деградация.
    pub hurt: Arc<[Arc<Clip>]>,
    /// Тяжёлое ранение: строка `Fall` ([`IdleInstanceSetup::fall_pool`]). May be empty, как
    /// сосед.
    pub fall: Arc<[Arc<Clip>]>,
}

impl StancePools {
    /// п. 2: ЯЧЕЙКА `[стойка][действие][класс]` этой строки — срез клипов, из которого
    /// `sub_44A000` берёт `аргумент % счёт` (`[ДИЗ 0x44A107: mov edi, [ebx + eax*4 + 0x2b8]]`,
    /// счёт из таблицы по `this+0x2B8`). Читается стороной ЛОГИКИ ([`PlayingAction`]'s writer in
    /// `crate::level::scene::GameScene::note_action_played`), чтобы выбрать вариант ДО пуша кадра
    /// и нести его на записи — у оригинала `+0x160` пишет та же половина сущности, что заказала
    /// действие (`sub_448B40` → слот 29).
    ///
    /// Действиям без собственной ячейки порта (`Use`/`Knockout`/`Reload`/`AimShoot`/
    /// `AimShootRecoil`, а также `Stay` самому) отдаётся `Stay`-срез — ЗЕРКАЛО
    /// защитного плеча [`Instance::pool_for`], чтобы читатели с двух сторон порта не разошлись:
    /// вариант, выбранный здесь, обязан лежать в том же срезе, из которого его играет инстанс.
    /// Ранения (`Hurt`/`Fall`) теперь ячейку ИМЕЮТ (симптом владельца «фигурка не качается»).
    #[must_use]
    pub fn cell(&self, action: Action) -> &[Arc<Clip>] {
        match action {
            Action::Lazy => &self.lazy,
            Action::Walk => &self.walk,
            Action::Run => &self.run,
            Action::Turn => &self.turn,
            Action::Shoot => &self.shoot,
            Action::ShootRecoil => &self.shoot_recoil,
            Action::Death => &self.death,
            Action::Hurt => &self.hurt,
            Action::Fall => &self.fall,
            _ => &self.stay,
        }
    }
}

/// The GPU-side settings a [`SkinPass`] is built with.
pub struct SkinPassSetup<'a> {
    pub camera_layout: &'a wgpu::BindGroupLayout,
    pub color_format: wgpu::TextureFormat,
    pub depth_format: wgpu::TextureFormat,
}

/// То, что нужно для постройки НОВОГО вида лежащего предмета уже ПОСЛЕ `create` —
/// раньше всё это жили локалами конструктора и умирали в нём. Скины предметов заводятся лениво,
/// во время игры (дроп с трупа рождает `ScatteredItem`, `[ДИЗ 0x40F350]` — там скин грузится
/// при создании), поэтому конвейер обязан переживать собственный конструктор.
pub(super) struct SkinResources {
    pub(super) shader: wgpu::ShaderModule,
    pub(super) pipeline_layout: wgpu::PipelineLayout,
    pub(super) material_layout: wgpu::BindGroupLayout,
    pub(super) sampler: wgpu::Sampler,
    pub(super) color_format: wgpu::TextureFormat,
    pub(super) depth_format: wgpu::TextureFormat,
}
