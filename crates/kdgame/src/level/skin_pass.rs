//! The GPU side of the level's whole population (M4.6): several placed, animated bodies
//! (`crate::level::gpu::PlacedCharacterInstance`), each independently posed and cross-faded, drawn
//! against shared per-KIND GPU resources rather than per-body ones.
//!
//! Structurally this is still [`super::particle_pass`]'s shape -- the simulation (clip sampling,
//! skinning: [`crate::model::pose`]/[`crate::model::skin_mesh`]) knows nothing about wgpu, and this
//! module only turns its output into buffers -- extended in M4.6 for two things a single body never
//! needed:
//!
//! # Kind-level GPU resource sharing (`oracle/KNOWN_DIVERGENCES.md`'s M4.6 entry)
//!
//! Several bodies sharing a skin (`crate::level::gpu::CharacterKind`, deduplicated by
//! `crate::level::scene::load_population` on normalized skin path) share:
//! * the shader module, sampler and pipeline layout -- built ONCE per [`SkinPass`], not once per
//!   body or per kind;
//! * one [`wgpu::RenderPipeline`] per DISTINCT [`BlendMode`] across every kind's every piece (a
//!   [`Kind`]'s own material state, not a per-body property) -- [`Self::pipelines`];
//! * one bind group (texture + sampler + alpha-test uniform) and one index buffer per
//!   `(kind, piece)` -- [`KindPiece`] -- since neither depends on which body is being drawn.
//!
//! Only the deformed vertex buffer is genuinely per-body (`InstancePiece`): every body's own pose
//! moves its vertices differently, so this is the one thing that cannot be shared.
//!
//! # Per-body clip re-pick and cross-fade (`sub_44A000` / `sub_455510`)
//!
//! A body's [`crate::model::skin_mesh::BoneBinding`] is rebuilt every time its current clip
//! switches (not just once at creation, unlike M4.5's single always-looping clip): different clips
//! are not guaranteed to carry the same bone list (`crate::model::skin_mesh`'s own doc, the
//! `women_army` case), so a binding resolved against the outgoing clip's bone order would silently
//! misindex the incoming one.
//!
//! # Idle dispatch (M4.9, `crate::logic::idle`)
//!
//! [`Instance`] no longer just spins one clip pool: it plays [`crate::model::species::Action::Stay`]
//! by default (species/*.txt's `SimpleStand`/`Freehands`/`Stay` cell -- typically ONE clip,
//! `f_st_stay_01`) and occasionally switches to `Action::Lazy`'s own pool (the SAME cell M4.6 used
//! exclusively) for a fidget, per `crate::logic::idle::dispatch`'s `Stay -> Lazy` roll -- see that
//! module's doc for the full state machine (`sub_443880`/`sub_448B40`/`sub_44AF50`), which this
//! module's [`Instance::update`] implements almost verbatim. [`IdleInstanceSetup::lazy_pool`] may be
//! empty (a species whose `Lazy` cell is blank in the data); [`Instance`] then never actually enters
//! `Lazy` (`Instance::resolved_next_action` falls back to `Stay`) rather than picking from nothing.
//!
//! Both pools share ONE [`crate::logic::rng::Lehmer`] stream per body (seeded from
//! [`super::gpu::PlacedCharacterInstance::rng_seed`]), for the very first clip, every roll, and
//! every variant re-pick within whichever pool is current (`sub_44A000`: `rand() % count`, no
//! weighting, no exclusion of the clip that just played) -- except the very first clip a body ever
//! plays, which cuts in with no blend at all (the original's own initialization passes a `0` blend
//! request). A finished clip's LAST sampled pose is frozen and cross-faded into the new clip's
//! freshly sampled pose over [`crate::model::pose::Clip::blend_duration`]
//! (`sub_455510`/`sub_4566E0`, `crate::logic::idle::requested_blend_seconds`'s `0.9`s for
//! `Lazy`/`Stay`). See [`Instance::update`].
//!
//! [`SkinPass::create`] (unchanged signature -- this crate's shadow/mutation test fixtures still
//! call it directly) builds every body with an empty `Lazy` pool, so those fixtures keep spinning a
//! single pool exactly as M4.6 left it, just now labeled `Stay`; the real population path
//! (`crate::level::gpu`) calls [`SkinPass::create_with_idle_pools`] instead, supplying each body's
//! real `Lazy` pool alongside its [`SkinInstanceSetup`].
//!
//! # Held item (M4 phase B, `sub_444CB0`)
//!
//! A body may also carry a prop in its right hand ([`IdleInstanceSetup::held_kind`]). The original
//! draws it as a separate mesh placed by `world = objWorld ∘ boneMatrix ∘ localPoint` off the
//! hardcoded bone `"Bip01 R Hand"` -- see [`crate::model::attachment`] for the disassembly and for
//! why there is no extra rotation in that chain. This module reproduces exactly that:
//!
//! * a prop's own geometry is built ONCE per kind, unposed, by
//!   [`crate::model::skin_mesh::SkinMesh::rest_positions`] ([`Kind::rest`]). That is not a
//!   shortcut: all 49 shipped weapon `.SKIN`s carry exactly one bone, named `Bip01 R Hand`, one
//!   influence per vertex, weight `1.0` -- measured, see that function's own doc -- so their
//!   vertices already live in the wielder's hand-bone space and there is nothing per-body to skin;
//! * per frame, the body's CURRENT pose (the same blended [`Pose`] its own vertices were deformed
//!   with, never a second sample) gives [`crate::model::attachment::held_item_world`], and the
//!   prop's vertices are transformed by that one matrix.
//!
//! The prop is drawn in the SAME pass, with the same pipelines/bind groups/index buffers as
//! bodies, immediately after the body that holds it, so a separate pass would only buy a second
//! set of pipelines and a second chance for the two to disagree about depth state.
//!
//! **A prop is USUALLY, not always, opaque geometry (M4-review correction).** Measured over all 31
//! shipped levels, the held props resolve to 149 `(kind, piece)` material slots: **147**
//! `BlendMode::Opaque`, **1** `Blend { SrcAlpha, InvSrcAlpha }` and **1**
//! `ModulateOpaqueFallback { DstColor, One }` -- both on the same prop, `energy`'s `mark21`
//! (`mark21shad`, which is also the single alpha-tested slot in the corpus, and `mark21gridshad`).
//! Those two pieces are drawn interleaved with opaque bodies under `depth_write_enabled: true`
//! with no back-to-front sort, which is not correct blending. It is also not a REGRESSION: BODY
//! pieces on the same maps already blend under exactly the same rule (measured: **139** of the
//! **1077** non-prop character `(kind, piece)` slots corpus-wide are non-`Opaque`), so ordering is
//! a pass-wide question (`oracle/KNOWN_DIVERGENCES.md`), not something the held-prop decision
//! introduced.
//!
//! Because the whole prop moves as
//! one rigid piece, the transform is applied on the CPU into the same per-body staging vertex
//! buffer bodies already use, rather than through a new per-instance model-matrix uniform (which
//! would need its own bind-group layout, shader and pipeline set); the mesh, textures and index
//! buffers themselves are still shared per KIND, so a weapon carried by 20 bodies is loaded once.
//!
//! `held_item_world` is `None` for a body whose current clip has no `Bip01 R Hand` track at all,
//! and such a body simply does not draw its prop for that frame rather than drawing it at the
//! body's origin. **This branch is a guard, not an observed case (M4-review correction):** on the
//! shipped corpus it never fires -- of the 434 armed bodies across all 31 levels, every clip in
//! every body's `Stay` and `Lazy` pool carries a `Bip01 R Hand` track (measured: 0 without). The
//! `mor_*` (monster) clips are the only shipped ones that lack the bone, and nothing that carries
//! a weapon plays them, so the correct reading is "the port refuses to guess where an unbound prop
//! goes", not "some bodies drop their weapon".
//!
//! # Rotation about the world's `+Z` axis
//!
//! [`super::gpu::PlacedCharacterInstance::facing_degrees`] rotates the body's already-deformed,
//! model-space vertices about world `+Z` BEFORE translating by [`Instance::position`]
//! (`world = rotation * deformed_local + position`) -- exactly `sub_449660`'s own `RotZ(stored)`
//! world matrix, so this pass consumes the stored facing RAW and must keep doing so; see
//! [`crate::logic::facing`] for the invariant and that field's own doc for how the shipped
//! clock-hour reading gets there.
//!
//! # Only the base stage draws; no lighting, no vertex color; cull_mode: None
//!
//! Unchanged from M4.5 -- see `oracle/KNOWN_DIVERGENCES.md`'s M4.5 entry for the full reasoning
//! (no lightmap UV set exists on a `.SKIN` at all; `tcGen reflection` is out of scope; a normal/
//! vertex-color attribute does not exist post-skinning; no measured front-face convention exists
//! for deformed character geometry the way `winding.rs` established one for level geometry).

use std::collections::HashMap;
use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Quat, Vec3};
use wgpu::util::DeviceExt;

use super::assets::DecodedTexture;
use super::gpu::{blend_state, pipeline_blend, ScatteredItemDraw, ScatteredItemKind};
use super::shader::BlendMode;
use crate::logic::idle::{self, DispatchOutcome};
use crate::logic::rng::Lehmer;
use crate::model::attachment;
use crate::model::pose::{Clip, Pose, DEFAULT_ANISPEED};
use crate::model::skin_mesh::{BoneBinding, DeformedMesh, SkinMesh};
use crate::model::species::Action;

/// M5.9: the cross-fade a STANCE change plays, in clip seconds — `sub_449800`'s own literal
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
struct MaterialUniform {
    alpha_ref: [f32; 4],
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
    /// M5.5c (`crate::logic::movement`'s own module doc): the body's `(SimpleStand, class, Walk)`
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
    /// M5.8: the body's `(SimpleStand, class, Run)` cell -- the SAME thing `walk_pool` is, one row
    /// down the species matrix, entered whenever the walker's own
    /// `crate::level::scene::PopulationPlacement::gait` is `crate::logic::movepoints::Gait::Run`
    /// (`crate::logic::movement::action_for`'s own table; the original picks the row by mask, `8`
    /// for `Walk` and `0x100` for `Run`, recon note `0x5476B0`). May be empty and often IS -- 10 of
    /// the 37 shipped species carry no `Run` clips at all -- but a body whose pool is empty can
    /// never be RUNNING either: that is exactly the case
    /// `crate::logic::movepoints::can_run` vetoes at load time, so the `Stay` fallback below is a
    /// defensive backstop here rather than a reachable path.
    pub run_pool: Arc<[Arc<Clip>]>,
    /// M5.5c: the body's `(SimpleStand, class, Turn)` cell -- what [`Instance::request_action`]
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
    /// ⭐ Ранения (anim code `4`, `crate::logic::shoot_activity::anim_action`): строка `Hurt`
    /// матрицы (`st_hurt_f/r/a_01..06` в данных). Клип, который повреждатель (`sub_584D60`)
    /// заказывает жертве ПОВЕРХ текущего движения, — «фигурка качается»
    /// (`GameScene::apply_bullet_arrival`'s hit clip). May be empty: приседные блоки шипнутых
    /// видов несут `-`; пустой пул fallback'ится в `Stay`, как все соседние.
    pub hurt_pool: Arc<[Arc<Clip>]>,
    /// ⭐ Тяжёлое ранение (anim code `7` → строка `Fall`, `f_st_fall`): тот же повреждатель при
    /// сумме физ. слотов урона более 40 (`damage::hit_reaction`). May be empty, как сосед.
    pub fall_pool: Arc<[Arc<Clip>]>,
    /// KDR-41: the body's `(stance, class, Death)` cell -- the row the death strategy plays as the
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

/// M5.9: the five clip pools ONE stance block of a body's `species/*.txt` resolves to — exactly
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
    /// KDR-41: the `Death` row -- see [`IdleInstanceSetup::death_pool`]. The cell the death
    /// strategy's last order plays from; unlike `stay` it MAY be empty (whole stance blocks ship a
    /// blank `Death` string), and an empty row falls back to `Stay` -- see
    /// [`Instance::resolved_next_action`]'s own doc for why that is a recorded degradation rather
    /// than the original's own behaviour.
    pub death: Arc<[Arc<Clip>]>,
    /// ⭐ Ранения: строка `Hurt` ([`IdleInstanceSetup::hurt_pool`]). May be empty (приседные
    /// блоки шипнутых видов несут `-`), fallback в `Stay` — записанная деградация.
    pub hurt: Arc<[Arc<Clip>]>,
    /// ⭐ Тяжёлое ранение: строка `Fall` ([`IdleInstanceSetup::fall_pool`]). May be empty, как
    /// сосед.
    pub fall: Arc<[Arc<Clip>]>,
}

impl StancePools {
    /// ⭐ KDR-34 п. 2: ЯЧЕЙКА `[стойка][действие][класс]` этой строки — срез клипов, из которого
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
    /// ⭐ Ранения (`Hurt`/`Fall`) теперь ячейку ИМЕЮТ (симптом владельца «фигурка не качается»).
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

/// ⭐ KDR-100: то, что нужно для постройки НОВОГО вида лежащего предмета уже ПОСЛЕ `create` —
/// раньше всё это жили локалами конструктора и умирали в нём. Скины предметов заводятся лениво,
/// во время игры (дроп с трупа рождает `ScatteredItem`, `[ДИЗ 0x40F350]` — там скин грузится
/// при создании), поэтому конвейер обязан переживать собственный конструктор.
struct SkinResources {
    shader: wgpu::ShaderModule,
    pipeline_layout: wgpu::PipelineLayout,
    material_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    color_format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
}

/// ⭐ KDR-100: одна нарисованная модель лежащего предмета — буферы под rest-геометрию вида
/// (`Kind::rest`), уже переведённую в мир его матрицей, и сама матрица (`position` ×
/// поворот вокруг вертикали × масштаб, `[ДИЗ 0x40F350..0x40F632]`: поля `+0x08..+0x18`).
struct ScatterInstance {
    kind_key: String,
    pieces: Vec<InstancePiece>,
}

/// One `(kind, piece)`'s shared GPU resources: the bind group (texture + sampler + alpha-test
/// uniform) and index buffer every body of this kind reuses unchanged, plus which
/// [`SkinPass::pipelines`] entry to draw it with. `vertex_count` is this piece's STATIC topology
/// vertex count (`crate::model::skin_mesh::SkinMesh::vertex_count`), used for stats reporting --
/// unlike an [`InstancePiece`]'s own staging buffer, this is meaningful even before the first
/// [`SkinPass::update`] ever runs.
struct KindPiece {
    pipeline_key: BlendMode,
    bind_group: wgpu::BindGroup,
    index: wgpu::Buffer,
    index_count: u32,
    vertex_count: usize,
}

/// One [`SkinKindSetup`]'s GPU resources: everything every [`Instance`] of this kind reuses.
struct Kind {
    mesh: Arc<SkinMesh>,
    /// Parallel to `mesh.pieces()`.
    pieces: Vec<KindPiece>,
    /// This kind's unposed, bone-local vertices (position + uv, per piece), built once and shared
    /// by every body that HOLDS this kind as a prop -- see the module doc's "Held item" section.
    /// `None` for a kind nothing holds, so an ordinary body kind costs nothing extra.
    rest: Option<Vec<Vec<SkinVertex>>>,
}

/// One piece's per-body vertex buffer -- the one thing that cannot be shared across bodies of the
/// same kind, since every body deforms independently.
struct InstancePiece {
    vertex: wgpu::Buffer,
    /// Reused every frame ([`super::particle_pass::MaterialGroup`]'s "a frame allocates nothing"
    /// convention).
    vertices: Vec<SkinVertex>,
}

/// One body's held prop (module doc's "Held item" section): which [`Kind`] it is, and the
/// per-body world-space staging buffers its rigid transform writes into.
struct HeldProp {
    /// Index into [`SkinPass::kinds`] -- the prop's own kind, not its holder's.
    kind: usize,
    /// Parallel to that kind's `pieces`.
    pieces: Vec<InstancePiece>,
    /// Whether the last [`Instance::update`] found a `Bip01 R Hand` in the body's current pose.
    /// `false` leaves the staging buffers untouched and skips the draw entirely, rather than
    /// drawing a stale (or origin-collapsed) prop -- module doc's `mor_*` case.
    visible: bool,
}

/// One placed, animated body's runtime state: which clip it is playing, its own cross-fade/re-pick
/// RNG stream, and its per-piece vertex buffers. See the module doc's "Per-body clip re-pick and
/// cross-fade" and "Idle dispatch" sections.
struct Instance {
    kind: usize,
    /// The body's `Action::Stay` pool (module doc: `SkinInstanceSetup::clip_pool`, possibly the
    /// only pool this body ever has -- see [`Self::pool_for`]).
    stay_pool: Arc<[Arc<Clip>]>,
    /// The body's `Action::Lazy` pool -- may be empty ([`IdleInstanceSetup::lazy_pool`]'s own doc).
    lazy_pool: Arc<[Arc<Clip>]>,
    /// The body's `Action::Walk` pool (M5.5c) -- may be empty ([`IdleInstanceSetup::walk_pool`]'s
    /// own doc).
    walk_pool: Arc<[Arc<Clip>]>,
    /// The body's `Action::Run` pool (M5.8) -- may be empty ([`IdleInstanceSetup::run_pool`]'s own
    /// doc).
    run_pool: Arc<[Arc<Clip>]>,
    /// The body's `Action::Turn` pool (M5.5c) -- may be empty ([`IdleInstanceSetup::turn_pool`]'s
    /// own doc).
    turn_pool: Arc<[Arc<Clip>]>,
    /// M13 (P1-16): the body's `Action::Shoot` pool -- may be empty.
    shoot_pool: Arc<[Arc<Clip>]>,
    /// M13 (P1-16): the body's `Action::ShootRecoil` pool -- may be empty.
    shoot_recoil_pool: Arc<[Arc<Clip>]>,
    /// ⭐ Ранения: `Action::Hurt` pool -- may be empty ([`IdleInstanceSetup::hurt_pool`]).
    hurt_pool: Arc<[Arc<Clip>]>,
    /// ⭐ Тяжёлое ранение: `Action::Fall` pool -- may be empty ([`IdleInstanceSetup::fall_pool`]).
    fall_pool: Arc<[Arc<Clip>]>,
    /// KDR-41: the body's `Action::Death` pool -- may be empty
    /// ([`IdleInstanceSetup::death_pool`]'s own doc). What a dead body freezes on.
    death_pool: Arc<[Arc<Clip>]>,
    rng: Lehmer,
    /// Which action's pool [`Self::current_clip`] indexes into -- always `Action::Stay` for a body
    /// built through plain [`SkinPass::create`] (module doc: those never see a non-empty
    /// `lazy_pool`, so [`crate::logic::idle::dispatch`]'s `Stay -> Lazy` roll always falls back).
    current_action: Action,
    /// Index into `Self::pool_for(current_action)` of the clip currently (or about to start)
    /// playing.
    current_clip: usize,
    /// `clock_seconds` at which `current_clip` began -- `Clip::sample`'s time argument is always
    /// `(clock_seconds - clip_start_clock) * anispeed` ([`SkinPass::anispeed`], the live
    /// `game.anispeed`), never raw `clock_seconds`.
    clip_start_clock: f32,
    /// `clock_seconds` at which this body's clip-FINISHED check (module doc: "Idle dispatch") was
    /// last allowed to run -- `update` only re-evaluates whether the current clip has finished once
    /// `clock_seconds - last_dispatch_clock >= idle::UPDATE_THROTTLE_SECONDS`; sampling the CURRENT
    /// pose for rendering happens every call regardless (`Self::update`'s own split).
    last_dispatch_clock: f32,
    /// Resolved against `pool_for(current_action)[current_clip]` -- rebuilt every time
    /// `current_clip`/`current_action` changes (module doc: a binding is only valid for the clip it
    /// was resolved against).
    binding: BoneBinding,
    deformed: DeformedMesh,
    /// The outgoing clip's pose, frozen at the instant of the last switch, cross-faded into the
    /// new clip's freshly sampled pose (module doc). `None` only for a body still on its very
    /// first clip (no previous pose exists to blend from yet). **Not** reset to `None` once a
    /// cross-fade completes (M4.7 review correction: a prior version of this doc comment claimed
    /// it was) -- `update`'s own blend guard (`raw_time < self.blend_duration`) already stops a
    /// finished cross-fade from being read again, and the field is simply overwritten with a fresh
    /// `Some` the next time a switch happens, so the stale value between those two points is
    /// harmless, just not `None`.
    previous_pose: Option<Pose>,
    /// This switch's cross-fade length, in the same already-`anispeed`-scaled time domain as
    /// `Clip::sample` (`Clip::blend_duration`'s own doc). `0.0` for the very first clip (instant
    /// cut, module doc).
    blend_duration: f32,
    position: Vec3,
    rotation: Quat,
    /// `sub_444CB0`'s `this+404` for this body -- the SAME placement `position`/`rotation` apply
    /// per vertex, in one matrix, so the prop and the hand holding it cannot drift apart by using
    /// two different spellings of one transform. Built by
    /// [`crate::model::attachment::object_world`] from the same two inputs `rotation`/`position`
    /// are; `tests/model_attachment.rs`'s `object_world_matches_the_skin_pass_placement_formula`
    /// is what pins the two spellings equal.
    object_world: Mat4,
    /// Parallel to `Kind::pieces` (via `Self::kind`).
    pieces: Vec<InstancePiece>,
    /// What this body holds in its right hand, if anything (module doc's "Held item" section).
    held: Option<HeldProp>,
    /// M8 (A): the pose the last [`Self::update`] actually deformed with — cross-fade already
    /// applied. `None` before the first update. Read by [`SkinPass::character_bone_world`] for the
    /// view-from-a-soldier camera; nothing else needs it, and nothing may re-sample the clip to get
    /// its own copy (see the assignment site).
    last_pose: Option<Pose>,
}

/// A body's clip switches at most this many times in one [`SkinPass::update`] call before giving up
/// and drawing whatever pose that leaves it at. Guards against a pathological (modded, never
/// shipped) zero- or near-zero-duration clip turning one frame's update into an infinite loop; every
/// shipped clip runs well over a second, so this is never reached on real data.
const MAX_CLIP_SWITCHES_PER_UPDATE: u32 = 64;

/// Everything needed to draw the level's whole population.
pub struct SkinPass {
    /// One [`wgpu::RenderPipeline`] per distinct [`BlendMode`] any kind's any piece resolved to --
    /// see the module doc's "Kind-level GPU resource sharing" section. Never empty when
    /// `instances` is not (every piece has a material, every material has a `BlendMode`).
    pipelines: HashMap<BlendMode, wgpu::RenderPipeline>,
    /// Parallel to the `kinds` slice [`Self::create`] was given.
    kinds: Vec<Kind>,
    /// Parallel to the `instances` slice [`Self::create`] was given.
    instances: Vec<Instance>,
    /// ⭐ KDR-100: виды лежащих предметов, уже построенные на GPU, по ключу скина. Отдельный
    /// список (не `kinds`): индексы `kinds` — нумерация ТЕЛ, на неё опирается вся логика
    /// (`drawn_body` и пуши), и сдвигать её появлением предмета нельзя.
    scatter_kinds: HashMap<String, (Arc<ScatteredItemKind>, Kind)>,
    /// ⭐ KDR-100: модели лежащих предметов текущего списка ([`Self::scatter_signature`]).
    scatter_items: Vec<ScatterInstance>,
    /// ⭐ KDR-100: список позиций прошлого `set_scattered_items` — кадр с тем же списком
    /// (неподвижный дроп) буферов не перестаивает.
    scatter_signature: Vec<ScatteredItemDraw>,
    /// ⭐ KDR-100: конвейер для постройки новых видов после `create` ([`SkinResources`]).
    resources: SkinResources,
    /// `game.anispeed` — the live playback multiplier every clip time in this pass is scaled by
    /// ([`Instance::update`]'s `raw_time`), i.e. this port's field-shaped stand-in for the
    /// original's `[0x6F1EAC]` global.
    ///
    /// In `kdgame.exe` this is not a per-pass value at all: every `Person`/`Vehicle` ctor
    /// (`0x441FE4`, `0x4423B0`) re-reads `game.anispeed` into `dword_70C378` and copies it into
    /// `dword_6F1EAC`, which is what the sampler (`sub_455920`) and the clip-end computation
    /// (`sub_4566E0`, `endTime = startTime + clipLen/anispeed`) both read. Every body in a level
    /// therefore runs at ONE value, so one field on the pass reproduces it exactly.
    ///
    /// Starts at [`DEFAULT_ANISPEED`] (the registry default a fixture with no config gets) and is
    /// overwritten by [`Self::set_anispeed`] — `crate::level::gpu::GpuLevel::set_anispeed`, driven
    /// by `crate::level::scene::GameScene`'s own config read.
    anispeed: f32,
}

impl SkinPass {
    /// Builds the pass for the level's whole population, with every body's `Lazy` pool empty
    /// (module doc: `crate::logic::idle::dispatch`'s `Stay -> Lazy` roll then always falls back to
    /// `Stay`, so a body built through this constructor just spins its one pool, unchanged from
    /// M4.6's shape). Kept at exactly this signature for this crate's shadow/mutation test
    /// fixtures, which call it directly; the real population path is
    /// [`Self::create_with_idle_pools`].
    pub fn create(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        setup: SkinPassSetup<'_>,
        kinds: Vec<SkinKindSetup<'_>>,
        instances: Vec<SkinInstanceSetup>,
    ) -> Self {
        let empty_lazy_pool: Arc<[Arc<Clip>]> = Arc::from(Vec::new());
        let instances = instances
            .into_iter()
            .map(|base| IdleInstanceSetup {
                base,
                lazy_pool: Arc::clone(&empty_lazy_pool),
                // M5.5c: `Self::create`'s own fixtures never walk (this crate's shadow/mutation
                // test fixtures, module doc) -- same empty-pool-shared-across-every-body shortcut
                // `lazy_pool` already took here.
                walk_pool: Arc::clone(&empty_lazy_pool),
                run_pool: Arc::clone(&empty_lazy_pool),
                turn_pool: Arc::clone(&empty_lazy_pool),
                shoot_pool: Arc::clone(&empty_lazy_pool),
                shoot_recoil_pool: Arc::clone(&empty_lazy_pool),
                hurt_pool: Arc::clone(&empty_lazy_pool),
                fall_pool: Arc::clone(&empty_lazy_pool),
                death_pool: Arc::clone(&empty_lazy_pool),
                held_kind: None,
            })
            .collect();
        Self::create_with_idle_pools(device, queue, setup, kinds, instances)
    }

    /// Builds the pass for the level's whole population (module doc's "Idle dispatch" section):
    /// each [`IdleInstanceSetup`] carries both idle pools a body needs.
    ///
    /// Depth is tested AND written: unlike halos/particles this is ordinary opaque geometry (see
    /// the module doc), so later opaque draws must be occluded by it and it must be occluded by
    /// them, in whichever order the level main pass submits them.
    pub fn create_with_idle_pools(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        setup: SkinPassSetup<'_>,
        kinds: Vec<SkinKindSetup<'_>>,
        instances: Vec<IdleInstanceSetup>,
    ) -> Self {
        let SkinPassSetup {
            camera_layout,
            color_format,
            depth_format,
        } = setup;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("skin shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("skin.wgsl").into()),
        });
        let material_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("skin material layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        // Repeat addressing, matching the level's own base-texture convention
        // (`base_texture.wgsl`'s sampler): a `.SKIN` piece samples its whole own texture, not a
        // shared atlas patch, so there is no cross-patch bleed risk that would call for clamping
        // (unlike the particle/halo sprite atlases, which clamp for exactly that reason). Built
        // ONCE per pass (module doc), not once per kind or per body.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("skin sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("skin pipeline layout"),
            bind_group_layouts: &[camera_layout, &material_layout],
            push_constant_ranges: &[],
        });

        let mut pipelines: HashMap<BlendMode, wgpu::RenderPipeline> = HashMap::new();
        let mut gpu_kinds = Vec::with_capacity(kinds.len());
        for kind in kinds {
            let mut pieces = Vec::with_capacity(kind.materials.len());
            for (piece, material) in kind.mesh.pieces().iter().zip(kind.materials.iter()) {
                pipelines.entry(material.blend).or_insert_with(|| {
                    build_pipeline(
                        device,
                        &shader,
                        &pipeline_layout,
                        color_format,
                        depth_format,
                        blend_state(pipeline_blend(material.blend)),
                    )
                });
                pieces.push(KindPiece::create(
                    device,
                    queue,
                    &material_layout,
                    &sampler,
                    piece.indices.clone(),
                    piece.uvs.len(),
                    material,
                ));
            }
            gpu_kinds.push(Kind {
                mesh: kind.mesh,
                pieces,
                rest: None,
            });
        }

        // Every kind somebody HOLDS gets its unposed, bone-local geometry built once, here, rather
        // than once per body (module doc's "Held item" section). A kind nobody holds keeps `None`
        // and pays nothing.
        for instance in &instances {
            if let Some(held) = instance.held_kind {
                if gpu_kinds[held].rest.is_none() {
                    gpu_kinds[held].rest = Some(rest_vertices(&gpu_kinds[held].mesh));
                }
            }
        }

        let gpu_instances = instances
            .into_iter()
            .map(|instance| {
                Instance::create(
                    device,
                    &gpu_kinds[instance.base.kind],
                    instance.held_kind.map(|held| (held, &gpu_kinds[held])),
                    instance,
                )
            })
            .collect();

        let resources = SkinResources {
            shader,
            pipeline_layout,
            material_layout,
            sampler,
            color_format,
            depth_format,
        };

        Self {
            pipelines,
            kinds: gpu_kinds,
            instances: gpu_instances,
            scatter_kinds: HashMap::new(),
            scatter_items: Vec::new(),
            scatter_signature: Vec::new(),
            resources,
            anispeed: DEFAULT_ANISPEED,
        }
    }

    /// Sets the live `game.anispeed` every clip time in this pass is scaled by
    /// ([`Self::anispeed`]'s own field doc for why one value covers the whole population).
    ///
    /// A non-finite or non-positive value is ignored rather than stored: `raw_time` would stop
    /// advancing (or run backwards) and every body would freeze mid-clip. The original has no such
    /// guard because its value comes from a slider clamped to `0.5..=5.0` (`sub_409D70`,
    /// `x*4.5 + 0.5`); this one exists only so a hand-edited `system.cfg` cannot stop the animation.
    pub fn set_anispeed(&mut self, anispeed: f32) {
        if anispeed.is_finite() && anispeed > 0.0 {
            self.anispeed = anispeed;
        }
    }

    /// ⭐ KDR-100: залить модели лежащих предметов этого кадра. Сцена зовёт КАЖДЫЙ кадр, поэтому
    /// первым делом — сравнение с прошлым списком: неподвижный дроп (общий случай) здесь ровно
    /// ничего не делает, перестройка буферов случается только на появление/изъятие предмета.
    ///
    /// Виды, которых ещё нет, строятся здесь же — конвейер лежит в [`Self::resources`], потому
    /// что после `create` это единственное место, где у прохода ещё есть всё для новой pipeline/
    /// бинд-группы. Геометрия предмета — [`rest_vertices`] вида, переведённая в мир ОДНОЙ
    /// матрицей `позиция × поворот(Z) × масштаб` — тот же приём, что у пропа в руке
    /// ([`Instance::update_held`]), потому что shipped-скины предметов однотонные
    /// (`Bip01 R Hand`, замер в разведке KDR-100).
    pub fn set_scattered_items(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        kinds: &[Arc<ScatteredItemKind>],
        items: &[ScatteredItemDraw],
    ) {
        if items == self.scatter_signature {
            return;
        }
        for kind in kinds {
            let built = match self.scatter_kinds.get(&kind.key) {
                Some((existing, _)) if Arc::ptr_eq(existing, kind) => continue,
                _ => self.build_scatter_kind(device, queue, kind),
            };
            self.scatter_kinds
                .insert(kind.key.clone(), (kind.clone(), built));
        }
        let mut scatter_items = Vec::with_capacity(items.len());
        for item in items {
            let Some((_, kind)) = self.scatter_kinds.get(&item.kind) else {
                // Вид не разрешился на стороне сцены (нет ни item_model-скина, ни What_is):
                // предмет не рисуется, как у оригинала не рисуется предмет с негрузящимся
                // скином. Диагностику даёт сцена, один раз на ключ.
                continue;
            };
            let Some(rest) = kind.rest.as_ref() else {
                continue;
            };
            // ⭐ KDR-146: обломок в полёте кувыркается по всем трём осям — полный поворот
            // `T·Rz·Ry·Rx·S`; ненулевые тангаж/крен включают его, лежащий предмет (нули)
            // рисуется прежней матрицей `T·Rz·S`. Порядок рысканье→тангаж→крен — тот же, что
            // у оригинальных осколков `Rz(γ)·Ry(β)·Rx(α)` ([ДИЗ sub_4D1570] — порядок
            // домножения трёх осевых матриц в тике стекла).
            let rotation = Mat4::from_rotation_z(item.rotation_degrees.to_radians());
            let rotation = if item.tilt_y_degrees != 0.0 || item.tilt_x_degrees != 0.0 {
                rotation
                    * Mat4::from_rotation_y(item.tilt_y_degrees.to_radians())
                    * Mat4::from_rotation_x(item.tilt_x_degrees.to_radians())
            } else {
                rotation
            };
            let matrix = Mat4::from_translation(Vec3::from(item.position))
                * rotation
                * Mat4::from_scale(Vec3::splat(item.scale));
            let mut pieces = staging_pieces(device, &kind.mesh, "scattered item vertices");
            for (piece, local) in pieces.iter_mut().zip(rest) {
                piece.vertices.clear();
                for vertex in local {
                    piece.vertices.push(SkinVertex {
                        position: matrix
                            .transform_point3(Vec3::from(vertex.position))
                            .to_array(),
                        uv: vertex.uv,
                    });
                }
                queue.write_buffer(&piece.vertex, 0, bytemuck::cast_slice(&piece.vertices));
            }
            scatter_items.push(ScatterInstance {
                kind_key: item.kind.clone(),
                pieces,
            });
        }
        self.scatter_items = scatter_items;
        self.scatter_signature = items.to_vec();
    }

    /// ⭐ KDR-100: постройка GPU-ресурсов одного НОВОГО вида лежащего предмета — тот же цикл,
    /// что в [`Self::create_with_idle_pools`] для видов населения, плюс сразу построенный
    /// [`Kind::rest`] (предмет не анимируется, deformed-поз у него нет и не будет).
    fn build_scatter_kind(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        kind: &ScatteredItemKind,
    ) -> Kind {
        let SkinResources {
            shader,
            pipeline_layout,
            material_layout,
            sampler,
            color_format,
            depth_format,
        } = &self.resources;
        let mut pieces = Vec::with_capacity(kind.materials.len());
        for (piece, material) in kind.mesh.pieces().iter().zip(kind.materials.iter()) {
            self.pipelines.entry(material.blend).or_insert_with(|| {
                build_pipeline(
                    device,
                    shader,
                    pipeline_layout,
                    *color_format,
                    *depth_format,
                    blend_state(pipeline_blend(material.blend)),
                )
            });
            pieces.push(KindPiece::create(
                device,
                queue,
                material_layout,
                sampler,
                piece.indices.clone(),
                piece.uvs.len(),
                &SkinMaterialSetup {
                    name: &material.name,
                    texture: material.texture.as_ref(),
                    blend: material.blend,
                    alpha_test: material.alpha_test,
                },
            ));
        }
        let mut built = Kind {
            mesh: Arc::clone(&kind.mesh),
            pieces,
            rest: None,
        };
        built.rest = Some(rest_vertices(&built.mesh));
        built
    }

    /// ⭐ KDR-100 диагностический шов: `(моделей в кадре, видов построено)` — оффскрин-прогон
    /// проверяет им, что дроп дошёл до рисованного списка, а не только до реестра.
    #[must_use]
    pub fn scattered_item_stats(&self) -> (usize, usize) {
        (self.scatter_items.len(), self.scatter_kinds.len())
    }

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

    /// ⭐ Где тело `index` стоит ПРЯМО СЕЙЧАС — то, что последним положил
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

    /// M5.5b: overrides body `index`'s rigid position/facing -- the same two inputs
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

    /// M5.5c: requests body `index` switch to `action` right now (`Instance::request_action`'s own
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

    /// ⭐ KDR-41: то же, что [`Self::set_character_action`], но вариант клипа приносит ВЫЗЫВАЮЩИЙ —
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

    /// ⭐ `R4d`: восстановить телу `index` движение, которое оно уже играло, начатое `since_clock`
    /// ([`Instance::restore_action`] — там же и три отличия от заказа смены). Зовут ровно из ветки
    /// СБОРКИ уровня, из записей реестра; вне её этому методу делать нечего. Индекс за границей —
    /// молчаливое не-действие, та же договорённость, что у [`Self::set_transform`].
    ///
    /// ⭐ KDR-41: `fixed_clip` — вариант клипа, выбранный на стороне логики; у живых тел `None`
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

    /// ⭐ `R4d` диагностический шов: какую строку матрицы клипов тело `index` играет прямо сейчас и
    /// с какого показания часов — то же «видно применённое, а не поставленное в очередь», что у
    /// [`Self::character_stance_pools`].
    #[must_use]
    pub fn character_action(&self, index: usize) -> Option<(Action, f32)> {
        self.instances
            .get(index)
            .map(|instance| (instance.current_action, instance.clip_start_clock))
    }

    /// ⭐ KDR-41 диагностический шов: какой НАБОР (строка, клип внутри строки) тело `index` играет
    /// прямо сейчас — тот самый `+0x160` оригинала `[ДИЗ 0x44A107..0x44A10E]`, снятый с рендера
    /// после применения. Без него «труп играет клип смерти» и «труп не меняет позу при
    /// пересборке» нечем проверить. `None` — тела нет.
    #[must_use]
    pub fn character_clip(&self, index: usize) -> Option<(Action, usize)> {
        self.instances
            .get(index)
            .map(|instance| (instance.current_action, instance.current_clip))
    }

    /// ⭐ 2026-08-14 (round 3): swaps the PROP body `index` holds in its right hand, live.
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

    /// M5.9: hands body `index` a different stance block's clip pools ([`StancePools`]) and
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
    /// ⭐ M8 (A): where one named bone of body `index` sits in the world THIS frame — the matrix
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

    /// Advances every body's clip-switch/cross-fade state to `clock_seconds`, re-deforms it, and
    /// uploads the result.
    pub fn update(&mut self, queue: &wgpu::Queue, clock_seconds: f32) {
        for instance in &mut self.instances {
            let kind = &self.kinds[instance.kind];
            let held_kind = instance.held.as_ref().map(|held| &self.kinds[held.kind]);
            instance.update(queue, kind, held_kind, clock_seconds, self.anispeed);
        }
    }

    /// Draws every body's every piece, one indexed draw call each.
    ///
    /// ⭐ `hidden` is M8 (A): the body the camera is INSIDE, which the original refuses to draw.
    /// `sub_445B70` is one line — `camera mode == 2 && this mesh == dword_70E844` — and
    /// `dword_70E844` is set in exactly one place, `sub_4B7C10`, to the mesh whose bone the camera
    /// was just attached to. Its held prop goes with it: the prop hangs off the same hand, and half
    /// a body filling the screen is worse than none.
    ///
    /// ⭐ `unseen` (п.32 аудита, туман войны): тела, которые сторона игрока ещё ни разу не видела
    /// на этой карте. У оригинала рендер каждого `RealEntity` стоит за флагом видимости
    /// (`sub_443EA0` гейтит слот 1 на `+584`/`+585`), и значок «замечен» держит только ВИДЕВШИХСЯ;
    /// порт прячет таких врагов ЦЕЛИКОМ — тело, предмет в руке (он висит на том же теле) и, снаружи
    /// этого прохода, тень. «Чёрных клеток» тумана НЕТ — только гейт сущностей, как у оригинала.
    pub fn draw<'pass>(
        &'pass self,
        pass: &mut wgpu::RenderPass<'pass>,
        camera_bind_group: &'pass wgpu::BindGroup,
        hidden: Option<usize>,
    ) {
        self.draw_with_hidden(pass, camera_bind_group, hidden, &Default::default());
    }

    /// [`Self::draw`] с набором невидимых тел: та же обёртка «старая сигнатура остаётся, новая
    /// несёт фог» — единственный потребитель обеих это `GpuLevel::render`.
    pub fn draw_with_hidden<'pass>(
        &'pass self,
        pass: &mut wgpu::RenderPass<'pass>,
        camera_bind_group: &'pass wgpu::BindGroup,
        hidden: Option<usize>,
        unseen: &std::collections::HashSet<usize>,
    ) {
        pass.set_bind_group(0, camera_bind_group, &[]);
        for (index, instance) in self.instances.iter().enumerate() {
            if hidden == Some(index) || unseen.contains(&index) {
                continue;
            }
            let kind = &self.kinds[instance.kind];
            self.draw_pieces(pass, kind, &instance.pieces);
            // Immediately after its holder (module doc's "Held item" section) -- same pipelines,
            // same depth state, so the ordering is only a matter of locality.
            if let Some(held) = instance.held.as_ref().filter(|held| held.visible) {
                self.draw_pieces(pass, &self.kinds[held.kind], &held.pieces);
            }
        }
        // ⭐ KDR-100: модели лежащих предметов — после всех тел, в том же проходе и с теми же
        // pipeline'ами (у оригинала скин ScatteredItem грузится тем же `sub_43BF40`, что и проп).
        // Обычная непрозрачная глубино-пишущая геометрия: соседний порядок с телами значения
        // не имеет, глубина всё разрулит.
        for scatter in &self.scatter_items {
            let Some((_, kind)) = self.scatter_kinds.get(&scatter.kind_key) else {
                continue;
            };
            self.draw_pieces(pass, kind, &scatter.pieces);
        }
    }

    /// One kind's pieces drawn against one set of already-uploaded per-body vertex buffers -- the
    /// body's own or its held prop's; nothing below this point can tell the two apart.
    fn draw_pieces<'pass>(
        &'pass self,
        pass: &mut wgpu::RenderPass<'pass>,
        kind: &'pass Kind,
        pieces: &'pass [InstancePiece],
    ) {
        for (kind_piece, instance_piece) in kind.pieces.iter().zip(pieces.iter()) {
            let Some(pipeline) = self.pipelines.get(&kind_piece.pipeline_key) else {
                // Every `BlendMode` a kind's piece carries was inserted into `pipelines` at
                // `create` time (the same loop that built `kind_piece` itself); unreachable in
                // practice, but this stays panic-free on data paths rather than `.expect`ing.
                continue;
            };
            pass.set_pipeline(pipeline);
            pass.set_bind_group(1, &kind_piece.bind_group, &[]);
            pass.set_vertex_buffer(0, instance_piece.vertex.slice(..));
            pass.set_index_buffer(kind_piece.index.slice(..), wgpu::IndexFormat::Uint16);
            pass.draw_indexed(0..kind_piece.index_count, 0, 0..1);
        }
    }
}

/// One empty, GPU-resident staging vertex buffer per piece of `mesh`, sized to that piece's vertex
/// count. Shared by a body's own deformed pieces and by its held prop's rigidly-placed ones -- both
/// upload the same [`SkinVertex`] layout every frame, only the transform differs.
fn staging_pieces(device: &wgpu::Device, mesh: &SkinMesh, label: &str) -> Vec<InstancePiece> {
    mesh.pieces()
        .iter()
        .map(|piece| {
            let vertex_count = piece.uvs.len();
            let vertex = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents: bytemuck::cast_slice(&vec![SkinVertex::default(); vertex_count.max(1)]),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            });
            InstancePiece {
                vertex,
                vertices: Vec::with_capacity(vertex_count),
            }
        })
        .collect()
}

/// One kind's unposed, bone-local vertices, per piece -- [`Kind::rest`]'s content.
///
/// Position comes from [`SkinMesh::rest_positions`] (every bone taken as identity), uv straight
/// off the piece. Held props are the only consumer: their vertices are already authored in the
/// wielder's hand-bone space, so this plus one matrix is the whole placement (module doc).
fn rest_vertices(mesh: &SkinMesh) -> Vec<Vec<SkinVertex>> {
    let mut deformed = DeformedMesh::for_mesh(mesh);
    mesh.rest_positions(&mut deformed);
    mesh.pieces()
        .iter()
        .enumerate()
        .map(|(index, piece)| {
            deformed
                .piece(index)
                .iter()
                .zip(&piece.uvs)
                .map(|(position, uv)| SkinVertex {
                    position: position.to_array(),
                    uv: *uv,
                })
                .collect()
        })
        .collect()
}

fn build_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    pipeline_layout: &wgpu::PipelineLayout,
    color_format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("skin pipeline"),
        layout: Some(pipeline_layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: "vs_main",
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<SkinVertex>() as wgpu::BufferAddress,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![
                    0 => Float32x3,
                    1 => Float32x2,
                ],
            }],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: "fs_main",
            targets: &[Some(wgpu::ColorTargetState {
                format: color_format,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            // M4.5/M4.6 scope: see the module doc's "cull_mode: None" section.
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: depth_format,
            depth_write_enabled: true,
            depth_compare: wgpu::CompareFunction::LessEqual,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    })
}

impl KindPiece {
    fn create(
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
    fn pool_for(&self, action: Action) -> &Arc<[Arc<Clip>]> {
        match action {
            Action::Lazy if !self.lazy_pool.is_empty() => &self.lazy_pool,
            Action::Walk if !self.walk_pool.is_empty() => &self.walk_pool,
            Action::Run if !self.run_pool.is_empty() => &self.run_pool,
            Action::Turn if !self.turn_pool.is_empty() => &self.turn_pool,
            Action::Shoot if !self.shoot_pool.is_empty() => &self.shoot_pool,
            Action::ShootRecoil if !self.shoot_recoil_pool.is_empty() => &self.shoot_recoil_pool,
            // ⭐ Ранения: строка `Hurt`/`Fall` матрицы — тот же закон «своя ячейка прежде
            // защитного `Stay`» (симптом владельца «фигурка не качается при попадании»).
            Action::Hurt if !self.hurt_pool.is_empty() => &self.hurt_pool,
            Action::Fall if !self.fall_pool.is_empty() => &self.fall_pool,
            // KDR-41: `Death` is action index 7 of the clip matrix -- one of the 17 positional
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
    /// KDR-41: `Death` is in the same "own cell first" list, NOT in the defensive `_ => false`
    /// arm. That placement is the whole point of the row: a body whose death cell resolved clips
    /// keeps playing them. A genuinely EMPTY death cell resolves to `Stay` here -- the port's
    /// fallback for the original's own empty-cell exit (`sub_44A000` leaves with the clip counter
    /// at zero and plays nothing; the shipped `Suit` block's blank `Death` string is that case).
    /// `oracle/KNOWN_DIVERGENCES.md` records the divergence: the port then freezes on a standing
    /// idle clip where the original would freeze on the pose the body was caught in.
    fn resolved_next_action(&self, action: Action) -> Action {
        let empty = match action {
            Action::Lazy => self.lazy_pool.is_empty(),
            Action::Walk => self.walk_pool.is_empty(),
            Action::Run => self.run_pool.is_empty(),
            Action::Turn => self.turn_pool.is_empty(),
            Action::Shoot => self.shoot_pool.is_empty(),
            Action::ShootRecoil => self.shoot_recoil_pool.is_empty(),
            // ⭐ Ранения: свой пул прежде защитного `Stay` ([`Self::pool_for`]).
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
    /// arms. Which of `Walk` and `Run` arrives is the walking body's own live gait (M5.8,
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
    /// KDR-41: `fixed_clip` carries the clip VARIANT the CALLER already chose, so a re-request of
    /// the same action (or a rebuild in between) replays the SAME variant instead of drawing a new
    /// one. `None` keeps the original's own pick -- `rand() % count` off the caller's roll
    /// (`sub_44A000`). An out-of-range index is ignored in favour of the random pick rather than
    /// trusted: a caller handing an index from a DIFFERENT pool (the empty-death-cell fallback
    /// above) must not panic the render path.
    fn request_action(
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

    /// ⭐ **`R4d`: поставить тело на движение, которое оно УЖЕ играет, начатое `since_clock`** —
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
    /// ⭐ **KDR-41, исключение: `fixed_clip` приносит вариант снаружи** — ровно тот `+0x160`
    /// оригинала, только носит его у порта сторона ЛОГИКИ (у трупа — дом показа
    /// [`crate::level::scene::GameScene::CorpseDisplay`]). Смерть выбирает клип один раз
    /// (`rand() % счёт` того же `sub_44A000`), и труп обязан застывать на нём через ЛЮБОЕ число
    /// пересборок, иначе мёртвая фигура меняет позу смерти при каждом переезде автобуса. Вне
    /// диапазона — тот же защитный случайный выбор, что у [`Self::request_action`]. Для ЖИВЫХ тел
    /// приходит `None`: их перевыбор при пересборке остаётся записанным долгом KDR-34 п. 2.
    fn restore_action(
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
    fn set_stance_pools(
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
    fn create(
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
    fn update(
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
        // ⭐ M8 (A): the SAME blended pose the vertices were deformed with, kept for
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
    fn update_held(&mut self, queue: &wgpu::Queue, held_kind: Option<&Kind>, pose: &Pose) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::assets::DecodedTexture;
    use crate::level::shader::BlendMode;
    use crate::model::skel::{Bone as SkelBone, PositionKey, RotationKey, Skel, Track};
    use crate::model::skn2::{BoneBind, Skin, SkinPiece, SkinVertex as SknVertex, Skinning};

    /// The vertex struct is what the pipeline's `array_stride` and `vertex_attr_array` claim it
    /// is; a padded or reordered struct would silently shear every triangle.
    #[test]
    fn the_vertex_layout_is_tightly_packed() {
        assert_eq!(std::mem::size_of::<SkinVertex>(), 5 * 4);
        assert_eq!(std::mem::size_of::<MaterialUniform>(), 16);
    }

    fn test_device() -> Option<(wgpu::Device, wgpu::Queue)> {
        pollster::block_on(async {
            let instance = wgpu::Instance::default();
            let adapter = instance
                .request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::HighPerformance,
                    force_fallback_adapter: false,
                    compatible_surface: None,
                })
                .await?;
            adapter
                .request_device(
                    &wgpu::DeviceDescriptor {
                        label: Some("skin-pass-test"),
                        required_features: wgpu::Features::empty(),
                        required_limits: adapter.limits(),
                        memory_hints: wgpu::MemoryHints::MemoryUsage,
                    },
                    None,
                )
                .await
                .ok()
        })
    }

    /// One piece, one vertex, bound entirely (weight `1.0`) to a bone named `"bone"` with a local
    /// offset of `(1, 0, 0)` -- just enough for [`update_moves_the_deformed_vertex_when_the_clock_advances`]
    /// to tell two different sampled times apart. The index list is a degenerate single (0,0,0)
    /// "triangle" -- fine for this fixture, which only exercises deformation, never a real draw.
    fn one_bone_one_vertex_mesh() -> SkinMesh {
        let piece = SkinPiece {
            name: "test_material".to_owned(),
            vertices: vec![SknVertex {
                position: [0.0; 3],
                normal: [0.0; 3],
                uv: [0.0, 0.0],
            }],
            indices: vec![0, 0, 0],
        };
        let mut bone_slots: [String; 5] = Default::default();
        bone_slots[0] = "bone".to_owned();
        let bind = BoneBind {
            bone_slots,
            pad0: 0,
            pad1: 0,
        };
        let skinning = Skinning {
            bucket_counts: [1, 0, 0, 0, 0],
            block_b: [0; 5],
            aux: 0,
            weight_blocks: [
                vec![vec![1.0, 0.0, 0.0, 1.0, 0.0]],
                vec![],
                vec![],
                vec![],
                vec![],
            ],
            binds: vec![bind],
        };
        let skin = Skin {
            payload_size: 0,
            version: 0x8001,
            pieces: vec![piece],
            skinning,
        };
        SkinMesh::build(&skin).expect("valid fixture mesh")
    }

    /// A clip whose one bone (`"bone"`) moves in a straight line from `(0,0,0)` at `t=0` to
    /// `(20,0,0)` at `t=10` (identity rotation throughout) -- a visibly different position at any
    /// two distinct sample times in `[0, 10]`.
    fn moving_clip() -> Clip {
        let skel = Skel {
            version: 0x8001,
            root: Track::default(),
            bones: vec![SkelBone {
                name: "bone".to_owned(),
                track: Track {
                    rotation: vec![RotationKey {
                        time: 0.0,
                        x: 0.0,
                        y: 0.0,
                        z: 0.0,
                        w: 1.0,
                    }],
                    position: vec![
                        PositionKey {
                            time: 0.0,
                            x: 0.0,
                            y: 0.0,
                            z: 0.0,
                        },
                        PositionKey {
                            time: 10.0,
                            x: 20.0,
                            y: 0.0,
                            z: 0.0,
                        },
                    ],
                },
            }],
        };
        Clip::from_skel(skel)
    }

    /// A clip whose one bone (`"bone"`) never moves: an empty track samples to `(0,0,0)`/identity
    /// at any time (`crate::model::pose::sample_position`/`sample_rotation`'s own doc), so this
    /// clip's DURATION is also `0.0` -- `Instance::update`'s loop breaks on `duration <= 0.0`
    /// before ever trying to switch, which is exactly the point: a single-clip pool built from this
    /// never re-picks or blends, so a test using it isolates whatever else `update` is doing (the
    /// placement/rotation transform) from clip-switch/cross-fade behavior entirely.
    fn static_clip() -> Clip {
        let skel = Skel {
            version: 0x8001,
            root: Track::default(),
            bones: vec![SkelBone {
                name: "bone".to_owned(),
                track: Track::default(),
            }],
        };
        Clip::from_skel(skel)
    }

    /// A clip whose one bone (`"bone"`) sits at the fixed `(x, 0, 0)` for its whole (zero) duration
    /// -- like [`static_clip`] but at a caller-chosen, non-zero position, so two clips built from
    /// this with different `x` are trivially distinguishable by which one a test observes played.
    fn constant_position_clip(x: f32) -> Clip {
        let skel = Skel {
            version: 0x8001,
            root: Track::default(),
            bones: vec![SkelBone {
                name: "bone".to_owned(),
                track: Track {
                    rotation: vec![RotationKey {
                        time: 0.0,
                        x: 0.0,
                        y: 0.0,
                        z: 0.0,
                        w: 1.0,
                    }],
                    position: vec![PositionKey {
                        time: 0.0,
                        x,
                        y: 0.0,
                        z: 0.0,
                    }],
                },
            }],
        };
        Clip::from_skel(skel)
    }

    /// A clip whose one bone (`"bone"`) sits at the fixed `(x, 0, 0)` for its whole NON-zero
    /// `duration` (two identical-position keys, one at `t = 0` and one at `t = duration`) -- unlike
    /// [`constant_position_clip`], this one DOES finish and dispatch (`Instance::update`'s loop
    /// only ever breaks on `duration <= 0.0`, module doc), while still sampling to the same trivial
    /// constant position throughout its whole life, so a test using it can reason about WHEN a
    /// switch happens without also having to hand-compute a moving position at that instant.
    fn finishing_clip(x: f32, duration: f32) -> Clip {
        let skel = Skel {
            version: 0x8001,
            root: Track::default(),
            bones: vec![SkelBone {
                name: "bone".to_owned(),
                track: Track {
                    rotation: vec![RotationKey {
                        time: 0.0,
                        x: 0.0,
                        y: 0.0,
                        z: 0.0,
                        w: 1.0,
                    }],
                    position: vec![
                        PositionKey {
                            time: 0.0,
                            x,
                            y: 0.0,
                            z: 0.0,
                        },
                        PositionKey {
                            time: duration,
                            x,
                            y: 0.0,
                            z: 0.0,
                        },
                    ],
                },
            }],
        };
        Clip::from_skel(skel)
    }

    /// A clip whose one bone (`"bone"`) moves in a straight line from `(0,0,0)` at `t=0` to
    /// `(end_x,0,0)` at `t=duration` -- like [`moving_clip`] but with a caller-chosen, short
    /// `duration` so a test can make it finish quickly without waiting out `moving_clip`'s own
    /// 10-unit (5 real second) length.
    fn moving_clip_of_duration(end_x: f32, duration: f32) -> Clip {
        let skel = Skel {
            version: 0x8001,
            root: Track::default(),
            bones: vec![SkelBone {
                name: "bone".to_owned(),
                track: Track {
                    rotation: vec![RotationKey {
                        time: 0.0,
                        x: 0.0,
                        y: 0.0,
                        z: 0.0,
                        w: 1.0,
                    }],
                    position: vec![
                        PositionKey {
                            time: 0.0,
                            x: 0.0,
                            y: 0.0,
                            z: 0.0,
                        },
                        PositionKey {
                            time: duration,
                            x: end_x,
                            y: 0.0,
                            z: 0.0,
                        },
                    ],
                },
            }],
        };
        Clip::from_skel(skel)
    }

    /// Builds a one-kind, one-instance [`SkinPass`] over [`one_bone_one_vertex_mesh`], for the
    /// mutation-coverage tests below that only vary `clip_pool`/`position`/`facing_degrees`/
    /// `rng_seed`. Returns `None` (caller should skip) exactly like [`test_device`] itself.
    fn build_test_pass(
        clip_pool: Vec<Arc<Clip>>,
        position: [f32; 3],
        facing_degrees: f32,
        rng_seed: u32,
    ) -> Option<(wgpu::Device, wgpu::Queue, SkinPass)> {
        build_test_pass_with_lazy(clip_pool, Vec::new(), position, facing_degrees, rng_seed)
    }

    /// Like [`build_test_pass`], but through [`SkinPass::create_with_idle_pools`] with an
    /// explicit, possibly non-empty, `lazy_pool` -- for the idle-dispatch integration tests below.
    fn build_test_pass_with_lazy(
        stay_pool: Vec<Arc<Clip>>,
        lazy_pool: Vec<Arc<Clip>>,
        position: [f32; 3],
        facing_degrees: f32,
        rng_seed: u32,
    ) -> Option<(wgpu::Device, wgpu::Queue, SkinPass)> {
        let (device, queue) = test_device()?;
        let camera_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("test camera layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let mesh = Arc::new(one_bone_one_vertex_mesh());
        let texture = DecodedTexture::checkerboard();
        let kinds = vec![SkinKindSetup {
            mesh: Arc::clone(&mesh),
            materials: vec![SkinMaterialSetup {
                name: "test_material",
                texture: &texture,
                blend: BlendMode::Opaque,
                alpha_test: None,
            }],
        }];
        let instances = vec![IdleInstanceSetup {
            base: SkinInstanceSetup {
                kind: 0,
                clip_pool: Arc::from(stay_pool),
                position,
                facing_degrees,
                rng_seed,
            },
            lazy_pool: Arc::from(lazy_pool),
            // M5.5c: the Stay/Lazy-only tests calling this helper never request `Action::Walk`/
            // `Action::Run`/`Action::Turn`, so an empty pool here is inert for them --
            // `build_test_pass_with_idle_pools` below is the richer helper the walk/run/turn tests
            // use instead.
            walk_pool: Arc::from(Vec::new()),
            run_pool: Arc::from(Vec::new()),
            turn_pool: Arc::from(Vec::new()),
            shoot_pool: Arc::from(Vec::new()),
            shoot_recoil_pool: Arc::from(Vec::new()),
            hurt_pool: Arc::from(Vec::new()),
            fall_pool: Arc::from(Vec::new()),
            death_pool: Arc::from(Vec::new()),
            held_kind: None,
        }];
        let pass = SkinPass::create_with_idle_pools(
            &device,
            &queue,
            SkinPassSetup {
                camera_layout: &camera_layout,
                color_format: wgpu::TextureFormat::Rgba8Unorm,
                depth_format: wgpu::TextureFormat::Depth32Float,
            },
            kinds,
            instances,
        );
        Some((device, queue, pass))
    }

    /// Like [`build_test_pass_with_lazy`], but with explicit `walk_pool`/`run_pool`/`turn_pool` too
    /// (M5.5c, M5.8) -- for the `request_action`/`set_character_action` integration tests below,
    /// which need a body that actually HAS something to switch into.
    #[allow(clippy::too_many_arguments)]
    fn build_test_pass_with_idle_pools(
        stay_pool: Vec<Arc<Clip>>,
        lazy_pool: Vec<Arc<Clip>>,
        walk_pool: Vec<Arc<Clip>>,
        run_pool: Vec<Arc<Clip>>,
        turn_pool: Vec<Arc<Clip>>,
        position: [f32; 3],
        facing_degrees: f32,
        rng_seed: u32,
    ) -> Option<(wgpu::Device, wgpu::Queue, SkinPass)> {
        let (device, queue) = test_device()?;
        let camera_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("test camera layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let mesh = Arc::new(one_bone_one_vertex_mesh());
        let texture = DecodedTexture::checkerboard();
        let kinds = vec![SkinKindSetup {
            mesh: Arc::clone(&mesh),
            materials: vec![SkinMaterialSetup {
                name: "test_material",
                texture: &texture,
                blend: BlendMode::Opaque,
                alpha_test: None,
            }],
        }];
        let instances = vec![IdleInstanceSetup {
            base: SkinInstanceSetup {
                kind: 0,
                clip_pool: Arc::from(stay_pool),
                position,
                facing_degrees,
                rng_seed,
            },
            lazy_pool: Arc::from(lazy_pool),
            walk_pool: Arc::from(walk_pool),
            run_pool: Arc::from(run_pool),
            turn_pool: Arc::from(turn_pool),
            shoot_pool: Arc::from(Vec::new()),
            shoot_recoil_pool: Arc::from(Vec::new()),
            hurt_pool: Arc::from(Vec::new()),
            fall_pool: Arc::from(Vec::new()),
            death_pool: Arc::from(Vec::new()),
            held_kind: None,
        }];
        let pass = SkinPass::create_with_idle_pools(
            &device,
            &queue,
            SkinPassSetup {
                camera_layout: &camera_layout,
                color_format: wgpu::TextureFormat::Rgba8Unorm,
                depth_format: wgpu::TextureFormat::Depth32Float,
            },
            kinds,
            instances,
        );
        Some((device, queue, pass))
    }

    /// Mutation coverage (M4.7 review, part 5(c) of the follow-up task): a mutation hardcoding
    /// `Instance::create`'s `rotation` to [`Quat::IDENTITY`] (ignoring `facing_degrees` entirely)
    /// leaves every EXISTING test green -- none of them used a nonzero facing with an offset bind
    /// pose that would visibly rotate. [`one_bone_one_vertex_mesh`]'s fixed local-space offset
    /// `(1, 0, 0)` rotated 90 degrees about `+Z` must land at `(0, 1, 0)`, not stay at `(1, 0, 0)`.
    #[test]
    fn instance_create_applies_facing_degrees_as_a_real_rotation_about_z() {
        let Some((_device, queue, mut pass)) =
            build_test_pass(vec![Arc::new(static_clip())], [0.0, 0.0, 0.0], 90.0, 1)
        else {
            eprintln!("skip: no wgpu adapter");
            return;
        };
        pass.update(&queue, 0.0);
        let vertex = pass
            .character_world_vertices(0)
            .next()
            .expect("one instance, one vertex");
        let expected = Vec3::new(0.0, 1.0, 0.0);
        assert!(
            (vertex - expected).length() < 1e-4,
            "a 90 degree facing must rotate the fixture's (1, 0, 0) offset to (0, 1, 0): got \
             {vertex:?}"
        );
    }

    /// Mutation coverage (M4.7 review, part 5(b) of the follow-up task): a mutation that replaces
    /// `Instance::create`'s `rng.next_below(clip_count)` with a hardcoded `0` (always playing
    /// `clip_pool[0]`, the M4.5 shape `TODO(M4.5)` marked for replacement) leaves every existing
    /// test green -- all of them either use a length-one pool or don't check WHICH clip played.
    /// `rng_seed: 2` is chosen so `Lehmer::new(2).next_below(2) == 1` (hand-verified against the
    /// generator's own Park-Miller step, `logic::rng`'s own module doc) -- the FIRST draw
    /// `Instance::create` makes picks `clip_pool[1]`, never `clip_pool[0]`.
    #[test]
    fn instance_create_picks_its_first_clip_from_the_rng_not_always_index_zero() {
        let clip_pool = vec![
            Arc::new(constant_position_clip(0.0)),
            Arc::new(constant_position_clip(100.0)),
        ];
        // ⭐ 2026-08-21: зерно 22245, а не 2. Целочисленный жребий движка (`sub_50B8E0`) делит
        // состояние на `0x7FFFFFFE / n` ДО остатка, поэтому при `n = 2` единицу даёт только
        // состояние из верхней половины домена; 22245 — наименьшее зерно с таким первым шагом.
        let Some((_device, queue, mut pass)) =
            build_test_pass(clip_pool, [0.0, 0.0, 0.0], 0.0, 22245)
        else {
            eprintln!("skip: no wgpu adapter");
            return;
        };
        pass.update(&queue, 0.0);
        let vertex = pass
            .character_world_vertices(0)
            .next()
            .expect("one instance, one vertex");
        // The fixture's fixed `(1, 0, 0)` bind offset (module doc) rides along on top of whichever
        // clip's bone position was picked.
        assert!(
            (vertex.x - 101.0).abs() < 1e-4,
            "первый `next_below(2)` при зерне 22245 равен 1, значит играть должен `clip_pool[1]` \
             (кость в x=100), а не `clip_pool[0]` (кость в x=0): получено {vertex:?}"
        );
    }

    /// ⭐ A3: the live `game.anispeed` must reach the SAMPLER, not just be stored on the pass.
    ///
    /// This is the half of the wiring a config-side test cannot see. `crate::level::scene`'s logic
    /// side divides root motion by the same number ([`crate::logic::movement::walking_speed`]), so a
    /// build where [`SkinPass::set_anispeed`] is accepted and then ignored walks bodies across the
    /// map at the config speed while their legs cycle at the compile-time default — the exact
    /// "legs stop matching the travel" failure [`DEFAULT_ANISPEED`]'s own doc warns about, and one
    /// that no assertion about the config value itself would catch.
    ///
    /// [`moving_clip`] moves the bone `(0,0,0) -> (20,0,0)` over a `duration()` of `10.0`, so the
    /// sampled position is linear in `raw_time = clock * anispeed`: at `clock = 1.0`, `anispeed
    /// 1.5` samples `3.0` and `anispeed 3.0` (what the original's `Options.exe` writes into
    /// `system.cfg`) samples `6.0`. The fixture's fixed `(1, 0, 0)` bind offset (module doc) is on
    /// top of both.
    #[test]
    fn set_anispeed_changes_the_pose_the_sampler_lands_on() {
        let expect_x = |anispeed: Option<f32>, clock: f32| -> Option<f32> {
            let (_device, queue, mut pass) =
                build_test_pass(vec![Arc::new(moving_clip())], [0.0, 0.0, 0.0], 0.0, 1)?;
            if let Some(anispeed) = anispeed {
                pass.set_anispeed(anispeed);
            }
            pass.update(&queue, clock);
            let x = pass
                .character_world_vertices(0)
                .next()
                .expect("one instance, one vertex")
                .x;
            Some(x)
        };
        let Some(shipped) = expect_x(None, 1.0) else {
            eprintln!("skip: no wgpu adapter");
            return;
        };
        assert!(
            (shipped - 4.0).abs() < 1e-3,
            "an untouched pass must still run at the registry default 1.5 (20 * 1.5/10 + 1 = 4.0), \
             got {shipped}"
        );
        let doubled = expect_x(Some(3.0), 1.0).expect("the adapter was there a moment ago");
        assert!(
            (doubled - 7.0).abs() < 1e-3,
            "at anispeed 3.0 the same instant must sample twice as far along the clip \
             (20 * 3.0/10 + 1 = 7.0), got {doubled} -- the value never reached `Clip::sample`"
        );
        // A value that would freeze or reverse playback is refused, not stored (`set_anispeed`).
        let guarded = expect_x(Some(0.0), 1.0).expect("the adapter was there a moment ago");
        assert!((guarded - shipped).abs() < 1e-3, "got {guarded}");
        let guarded = expect_x(Some(f32::NAN), 1.0).expect("the adapter was there a moment ago");
        assert!((guarded - shipped).abs() < 1e-3, "got {guarded}");
    }

    /// Mutation coverage (M4.7 review, part 5(a) of the follow-up task): a mutation that always
    /// takes `update`'s unblended `pose` (dropping the `previous_pose`/`blend_duration` cross-fade
    /// branch entirely) leaves every existing test green -- none of them samples a point inside an
    /// active cross-fade window. A single-clip pool built from [`moving_clip`] (bone moving `(0,0,0)`
    /// to `(20,0,0)` over a `duration()` of `10.0`, `DEFAULT_ANISPEED = 1.5` so one real playthrough
    /// takes `10.0 / 1.5 = 6.6667` wall-clock seconds) always re-picks the SAME clip on loop (a
    /// length-one pool has nothing else to draw), so `clock_seconds = 6.8` lands `0.2` (scaled) past
    /// a deterministic switch, inside the default `0.5`-scaled blend window `Clip::blend_duration`
    /// caps this clip's request to.
    #[test]
    fn update_blends_the_previous_clips_frozen_pose_into_the_new_one_after_a_switch() {
        let Some((_device, queue, mut pass)) =
            build_test_pass(vec![Arc::new(moving_clip())], [0.0, 0.0, 0.0], 0.0, 1)
        else {
            eprintln!("skip: no wgpu adapter");
            return;
        };
        pass.update(&queue, 6.8);
        let vertex = pass
            .character_world_vertices(0)
            .next()
            .expect("one instance, one vertex");
        // Hand-computed expectation (module doc's own numbers): a single `update` jump from
        // creation straight to `6.8` still clears the idle-dispatch throttle (`6.8 - 0.0 >=
        // idle::UPDATE_THROTTLE_SECONDS`), so the switch still happens on this one call. The
        // finished loop's last pose froze at bone position (20, 0, 0); `Stay`'s pool has only this
        // one clip (a length-one pool, `lazy_pool` empty, so `dispatch`'s `Stay -> Lazy` roll always
        // falls back to `Stay` too), so the SAME clip restarts: the new loop resumed at
        // raw_time=0.2 (scaled), sampling bone position (0.4, 0, 0); blend weight = 0.2 / 0.9 =
        // 2/9, so the blended bone position is `20 * (7/9) + 0.4 * (2/9) = 15.6444...`. The
        // fixture's fixed `(1, 0, 0)` bind offset (module doc) adds on top: `16.6444...`. An
        // unblended read would instead land at `0.4 + 1 = 1.4`.
        assert!(
            (vertex.x - 16.6444).abs() < 1e-2,
            "the cross-fade must still be blending in the previous clip's frozen pose at this \
             instant: got {vertex:?}, expected x near 16.6444 (an unblended `1.4` would mean the \
             cross-fade never ran)"
        );
    }

    /// Mutation coverage (Part C of the M4.6 task): a mutation that hardcodes `update`'s sampled
    /// `time` to `0.0` (freezing every body's pose) leaves `at_zero == at_one` here; the real
    /// computation (`(clock_seconds - clip_start_clock) * DEFAULT_ANISPEED`) does not.
    #[test]
    fn update_moves_the_deformed_vertex_when_the_clock_advances() {
        let Some((device, queue)) = test_device() else {
            eprintln!("skip: no wgpu adapter");
            return;
        };
        let camera_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("test camera layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let mesh = Arc::new(one_bone_one_vertex_mesh());
        let clip = Arc::new(moving_clip());
        let texture = DecodedTexture::checkerboard();
        let kinds = vec![SkinKindSetup {
            mesh: Arc::clone(&mesh),
            materials: vec![SkinMaterialSetup {
                name: "test_material",
                texture: &texture,
                blend: BlendMode::Opaque,
                alpha_test: None,
            }],
        }];
        let instances = vec![SkinInstanceSetup {
            kind: 0,
            clip_pool: Arc::from(vec![Arc::clone(&clip)]),
            position: [0.0, 0.0, 0.0],
            facing_degrees: 0.0,
            rng_seed: 1,
        }];
        let mut pass = SkinPass::create(
            &device,
            &queue,
            SkinPassSetup {
                camera_layout: &camera_layout,
                color_format: wgpu::TextureFormat::Rgba8Unorm,
                depth_format: wgpu::TextureFormat::Depth32Float,
            },
            kinds,
            instances,
        );

        pass.update(&queue, 0.0);
        let at_zero = pass.instances[0].pieces[0].vertices[0].position;
        pass.update(&queue, 1.0);
        let at_one = pass.instances[0].pieces[0].vertices[0].position;

        assert_ne!(
            at_zero, at_one,
            "the deformed vertex must move as the clock advances -- a frozen `time` would leave \
             both equal"
        );
    }

    /// Mutation coverage (M4.7 review, part 2 of the follow-up task): the existing "postured
    /// correctly" tests all validate [`super::gpu::PlacedCharacterInstance::position`] (a CPU
    /// field, unrelated to what actually got written to a vertex buffer), so a mutation that
    /// changes `Instance::update`'s `world = self.rotation * *position + self.position` to just
    /// `self.rotation * *position` (dropping the placement entirely) left every one of them green.
    /// This asserts against `character_world_vertices`'s own UPLOADED output instead: with an
    /// identity rotation (`facing_degrees: 0.0`) and the single fixture bone sitting at its clip's
    /// local origin at `t = 0.0` (`moving_clip`'s own doc), the fixture's one vertex deforms to its
    /// bind offset `(1, 0, 0)` (`one_bone_one_vertex_mesh`'s own doc) in LOCAL space, so the
    /// UPLOADED world vertex must be exactly [`Instance::position`] plus that fixed offset --
    /// [`Instance::position`] alone (`[0.0; 3]` with the offset only) would mean the placement
    /// never made it into the buffer at all.
    #[test]
    fn update_applies_the_body_s_world_placement_to_the_uploaded_vertex() {
        let Some((device, queue)) = test_device() else {
            eprintln!("skip: no wgpu adapter");
            return;
        };
        let camera_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("test camera layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let mesh = Arc::new(one_bone_one_vertex_mesh());
        let clip = Arc::new(moving_clip());
        let texture = DecodedTexture::checkerboard();
        let kinds = vec![SkinKindSetup {
            mesh: Arc::clone(&mesh),
            materials: vec![SkinMaterialSetup {
                name: "test_material",
                texture: &texture,
                blend: BlendMode::Opaque,
                alpha_test: None,
            }],
        }];
        let placement = [10.0, 5.0, -3.0];
        let instances = vec![SkinInstanceSetup {
            kind: 0,
            clip_pool: Arc::from(vec![Arc::clone(&clip)]),
            position: placement,
            facing_degrees: 0.0,
            rng_seed: 1,
        }];
        let mut pass = SkinPass::create(
            &device,
            &queue,
            SkinPassSetup {
                camera_layout: &camera_layout,
                color_format: wgpu::TextureFormat::Rgba8Unorm,
                depth_format: wgpu::TextureFormat::Depth32Float,
            },
            kinds,
            instances,
        );

        pass.update(&queue, 0.0);
        let world_vertices: Vec<Vec3> = pass.character_world_vertices(0).collect();
        // `one_bone_one_vertex_mesh`'s own doc: the fixture's bind offset is `(1, 0, 0)`, and the
        // bone sits at its clip's local origin at `t = 0.0` (`moving_clip`'s own doc), so the
        // deformed LOCAL vertex is `(1, 0, 0)` -- the body's world placement is added on top of it.
        let expected = Vec3::from(placement) + Vec3::new(1.0, 0.0, 0.0);

        assert_eq!(
            world_vertices,
            vec![expected],
            "the fixture's one vertex deforms to (1, 0, 0) in local space at t=0, so its UPLOADED \
             world position must be exactly the body's placement offset by that -- dropping `+ \
             self.position` from `update` would leave this at (1, 0, 0) instead"
        );
    }

    /// Mutation coverage (M4.9): a mutation that made [`Instance::create`] pick its very first clip
    /// from `Action::Lazy` instead of `Action::Stay` (or that swapped which field
    /// [`IdleInstanceSetup`] feeds into `stay_pool`/`lazy_pool`) would read the `Lazy` pool's
    /// distinguishing position (`999`) here instead of `Stay`'s (`100`). Both pools are zero
    /// duration (`constant_position_clip`), so nothing ever switches during this test -- it isolates
    /// exactly which pool a fresh body starts on.
    #[test]
    fn a_fresh_body_defaults_to_the_stay_pool_not_lazy() {
        let stay_pool = vec![Arc::new(constant_position_clip(100.0))];
        let lazy_pool = vec![Arc::new(constant_position_clip(999.0))];
        let Some((_device, queue, mut pass)) =
            build_test_pass_with_lazy(stay_pool, lazy_pool, [0.0, 0.0, 0.0], 0.0, 1)
        else {
            eprintln!("skip: no wgpu adapter");
            return;
        };
        pass.update(&queue, 0.0);
        let vertex = pass
            .character_world_vertices(0)
            .next()
            .expect("one instance, one vertex");
        assert!(
            (vertex.x - 101.0).abs() < 1e-4,
            "a fresh body must default to Action::Stay's pool (bone at x=100, +1 bind offset = \
             101), not Lazy's (x=999): got {vertex:?}"
        );
    }

    /// Mutation coverage (M4.9, task's "троттлинг 1/3с" requirement): a mutation that dropped
    /// `Instance::update`'s throttle guard entirely (running the clip-finished check every frame,
    /// M4.6's shape) would already have switched/restarted the clip by the SECOND assertion below,
    /// changing the sampled position away from the frozen end-of-clip value this test expects.
    ///
    /// The fixture's `Stay` clip finishes (real time) at `0.137 / 1.5 = 0.091`s; `idle::
    /// UPDATE_THROTTLE_SECONDS` is `~0.333`, so a call at `clock = 0.3` is well past the clip's own
    /// end but still short of the FIRST time the throttle is even allowed to check for it (module
    /// doc's "own throttle" section) -- the render must simply hold the clip's last frame, not
    /// advance past it or restart.
    #[test]
    fn a_finished_clip_freezes_until_the_throttle_allows_a_dispatch_check() {
        // A MOVING clip, not a constant one (unlike `finishing_clip`/`constant_position_clip`):
        // restarting it samples a visibly different position than freezing on its last frame does,
        // which is exactly what lets this test tell "still frozen" apart from "silently switched"
        // -- a clip that always resamples to the same constant value could not (a mutation dropping
        // the throttle guard entirely still passed against a constant-position fixture, since
        // freezing on it and restarting it look identical).
        // `0.137` (not a round `0.1`): the throttle-catch-up loop below restarts this clip several
        // times before the final assertion's `clock_seconds`, and a duration that evenly divides
        // that clock would land the final restart EXACTLY on its own boundary (`raw_time == 0`,
        // matching the frozen end value by coincidence, the same trap `sub_44AF50`'s real jitter
        // exists to avoid at the population level -- module doc's "own throttle" section).
        let stay_pool = vec![Arc::new(moving_clip_of_duration(100.0, 0.137))];
        let Some((_device, queue, mut pass)) = build_test_pass(stay_pool, [0.0, 0.0, 0.0], 0.0, 1)
        else {
            eprintln!("skip: no wgpu adapter");
            return;
        };
        // Past the clip's own end (raw_time = 0.28 * 1.5 = 0.42 > duration 0.137) but the throttle
        // has NEVER fired yet (0.28 - 0.0 = 0.28 < idle::UPDATE_THROTTLE_SECONDS): the render must
        // hold the clip's LAST frame (bone x=100, +1 bind offset = 101), not restart it.
        pass.update(&queue, 0.28);
        let frozen = pass
            .character_world_vertices(0)
            .next()
            .expect("one instance, one vertex");
        assert!(
            (frozen.x - 101.0).abs() < 1e-3,
            "a finished clip must freeze at its own last frame (bone x=100, +1 bind offset = 101) \
             until the throttle allows a dispatch check: got {frozen:?}"
        );

        // Now past the throttle (0.9 - 0.0 = 0.9 >= idle::UPDATE_THROTTLE_SECONDS): the dispatch
        // check finally runs (possibly several times, catching up on every cycle the clip
        // completed while frozen -- module doc's `MAX_CLIP_SWITCHES_PER_UPDATE` bound), landing
        // partway through a freshly restarted (and still cross-fading) clip rather than pinned to
        // the frozen end value -- proving the freeze above was not simply a permanently stuck body.
        pass.update(&queue, 0.9);
        let after_dispatch = pass
            .character_world_vertices(0)
            .next()
            .expect("one instance, one vertex");
        assert!(
            (after_dispatch.x - frozen.x).abs() > 1.0,
            "once the throttle allows it, the body must actually resume (a mid-cycle/blended \
             position, not still pinned to the frozen {frozen:?}): got {after_dispatch:?}"
        );
    }

    /// Integration coverage for the WIRING between [`Instance`] and `crate::logic::idle` (the
    /// probability itself, and the impossibility of `Lazy -> Lazy`, are covered directly and
    /// statistically in `crate::logic::idle`'s own tests): a body whose `Stay` clip finishes and
    /// whose roll succeeds must actually start playing its DISTINCT `Lazy` pool. Mutation coverage:
    /// a mutation that swapped `Action::Lazy`/`Action::Stay` in [`Instance::pool_for`], or that fed
    /// `idle::dispatch` a stale `current_action`, would read the `Stay` pool's position (`0`) here
    /// instead of `Lazy`'s (`500`).
    #[test]
    fn a_successful_stay_to_lazy_roll_actually_plays_the_distinct_lazy_pool() {
        // Finds a seed whose FIRST clip-finish roll succeeds -- mirrors exactly the three draws
        // `Instance` itself makes before reaching that roll: one to pick the very first clip out of
        // a length-one `Stay` pool (`Instance::create`'s own `rng.next_below(clip_count)`, always
        // `0` here regardless of its value, so simulated with a throwaway draw of the same shape);
        // one for the throttle firing's own jitter draw (`Instance::update`'s
        // `idle::throttle_jitter_seconds` call, BEFORE the dispatch loop even starts); then
        // `idle::dispatch`'s own `Stay -> Lazy` roll.
        let seed = (1u32..10_000)
            .find(|&seed| {
                let mut rng = Lehmer::new(seed);
                let _ = rng.next_below(1);
                let _ = idle::throttle_jitter_seconds(&mut rng);
                matches!(
                    idle::dispatch(Action::Stay, &mut rng),
                    DispatchOutcome::Switch {
                        action: Action::Lazy
                    }
                )
            })
            .expect("~6.1% of seeds succeed; 10_000 seeds must contain at least one");

        // Duration 0.1 (scaled): finishes in real time at 0.1 / 1.5 = 0.067s, well before the
        // throttle even allows a check, so the actual switch happens on the FIRST call past
        // `idle::UPDATE_THROTTLE_SECONDS`. Duration 2.0 (scaled) for `Lazy`: long enough that it has
        // not ALSO finished (and dispatched back to `Stay`, `Lazy`'s own one-shot rule) by the time
        // this test samples it.
        let stay_pool = vec![Arc::new(finishing_clip(0.0, 0.1))];
        let lazy_pool = vec![Arc::new(finishing_clip(500.0, 2.0))];
        let Some((_device, queue, mut pass)) =
            build_test_pass_with_lazy(stay_pool, lazy_pool, [0.0, 0.0, 0.0], 0.0, seed)
        else {
            eprintln!("skip: no wgpu adapter");
            return;
        };
        // Past the throttle (0.4 - 0.0 = 0.4 >= idle::UPDATE_THROTTLE_SECONDS): the Stay clip has
        // long finished (raw_time = 0.6 > duration 0.1), so the dispatch check runs, rolls (this
        // seed's guaranteed success), and switches to Lazy.
        pass.update(&queue, 0.4);
        // Past Lazy's own 0.9s blend window (`idle::requested_blend_seconds(Lazy)`, capped by
        // `Clip::blend_duration` -- `0.9 * 2.0 = 1.8` would be the cap, so the UNCAPPED request of
        // `0.9` applies directly): the switch left `clip_start_clock` at `0.1 / 1.5 = 0.067`, so
        // raw_time since it is `(0.7 - 0.067) * 1.5 = 0.95`, past `0.9`, and the blend has fully
        // settled on Lazy's own pose rather than still averaging in Stay's frozen one.
        pass.update(&queue, 0.7);
        let vertex = pass
            .character_world_vertices(0)
            .next()
            .expect("one instance, one vertex");
        assert!(
            (vertex.x - 501.0).abs() < 1e-2,
            "a successful Stay -> Lazy roll must actually play the Lazy pool (bone x=500, +1 bind \
             offset = 501), not remain on Stay's (x=0): got {vertex:?}"
        );
    }

    // --- M5.5c: `set_character_action`/`request_action` (`sub_448B40`) -------------------------

    /// A fresh body defaults to `Stay` ([`a_fresh_body_defaults_to_the_stay_pool_not_lazy`]); one
    /// `set_character_action(Walk)` request must switch it straight to the DISTINCT `Walk` pool,
    /// with no clip having to finish first (`Instance::update`'s own auto-dispatch never does this
    /// on its own -- `Action::Walk` is not reachable through `crate::logic::idle::dispatch`'s
    /// `ONE_SHOT_MASK` at all). Mutation coverage: a mutation that fed `pool_for`/
    /// `resolved_next_action` the wrong action, or that made `request_action` a no-op regardless of
    /// `should_restart`, would read the `Stay` pool's position (`0`) here instead of `Walk`'s
    /// (`500`).
    #[test]
    fn set_character_action_switches_a_standing_body_straight_into_its_walk_pool() {
        let stay_pool = vec![Arc::new(constant_position_clip(0.0))];
        let walk_pool = vec![Arc::new(constant_position_clip(500.0))];
        let Some((_device, queue, mut pass)) = build_test_pass_with_idle_pools(
            stay_pool,
            Vec::new(),
            walk_pool,
            Vec::new(),
            Vec::new(),
            [0.0, 0.0, 0.0],
            0.0,
            1,
        ) else {
            eprintln!("skip: no wgpu adapter");
            return;
        };
        pass.update(&queue, 0.0);
        pass.set_character_action(0, Action::Walk, 0.0);
        // Past `Walk`'s own requested blend (`idle::requested_blend_seconds(Walk)` = 0.5s,
        // uncapped since the fixture clip is zero-duration): the switch has fully settled.
        pass.update(&queue, 0.6);
        let vertex = pass
            .character_world_vertices(0)
            .next()
            .expect("one instance, one vertex");
        assert!(
            (vertex.x - 501.0).abs() < 1e-2,
            "requesting Action::Walk must actually play the Walk pool (bone x=500, +1 bind offset \
             = 501), not remain on Stay's (x=0): got {vertex:?}"
        );
    }

    /// M5.8: the same switch, one row further down the species matrix. `Action::Run` must play the
    /// body's OWN `Run` pool, not its `Walk` pool and not `Stay` -- the renderer half of "running
    /// picks the `Run` row" (`crate::logic::movement::action_for`). The three pools carry three
    /// distinct positions precisely so a mutation collapsing `Run` onto either neighbour is visible
    /// as a wrong number rather than as a passing test.
    #[test]
    fn set_character_action_run_plays_the_run_pool_not_the_walk_pool() {
        let stay_pool = vec![Arc::new(constant_position_clip(0.0))];
        let walk_pool = vec![Arc::new(constant_position_clip(500.0))];
        let run_pool = vec![Arc::new(constant_position_clip(900.0))];
        let Some((_device, queue, mut pass)) = build_test_pass_with_idle_pools(
            stay_pool,
            Vec::new(),
            walk_pool,
            run_pool,
            Vec::new(),
            [0.0, 0.0, 0.0],
            0.0,
            1,
        ) else {
            eprintln!("skip: no wgpu adapter");
            return;
        };
        pass.update(&queue, 0.0);
        pass.set_character_action(0, Action::Run, 0.0);
        pass.update(&queue, 0.6);
        let vertex = pass
            .character_world_vertices(0)
            .next()
            .expect("one instance, one vertex");
        assert!(
            (vertex.x - 901.0).abs() < 1e-2,
            "requesting Action::Run must play the Run pool (bone x=900, +1 bind offset = 901), \
             not the Walk pool's 501 and not Stay's 1: got {vertex:?}"
        );
    }

    /// M5.8's own empty-pool fallback (the same one `Lazy`/`Turn` already have): a body whose `Run`
    /// cell is blank in the data falls back to `Stay`, never to an empty-pool index panic. Not a
    /// reachable path for a real body -- `crate::logic::movepoints::can_run` refuses to put one into
    /// `Gait::Run` at all when this pool is empty -- but `request_action` itself must not depend on
    /// that being true.
    #[test]
    fn requesting_run_with_an_empty_run_pool_falls_back_to_stay() {
        let stay_pool = vec![Arc::new(constant_position_clip(0.0))];
        let Some((_device, queue, mut pass)) = build_test_pass_with_idle_pools(
            stay_pool,
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            [0.0, 0.0, 0.0],
            0.0,
            1,
        ) else {
            eprintln!("skip: no wgpu adapter");
            return;
        };
        pass.update(&queue, 0.0);
        pass.set_character_action(0, Action::Run, 0.0);
        pass.update(&queue, 0.6);
        let vertex = pass
            .character_world_vertices(0)
            .next()
            .expect("one instance, one vertex");
        assert!(
            (vertex.x - 1.0).abs() < 1e-2,
            "an empty Run pool must fall back to Stay (bone x=0, +1 bind offset = 1): got {vertex:?}"
        );
    }

    /// Once walking, `Instance::update`'s own LOOPING-group auto-dispatch (`crate::logic::idle::
    /// dispatch`'s `Walk`/`Turn`/`Run` branch) must keep the SAME action, only re-picking a variant
    /// -- this is the "Walk/Turn/Run branches ... get real inputs" wiring the task asks for:
    /// nothing in this crate ever exercised `idle::dispatch(Action::Walk, ..)` live before
    /// `set_character_action` existed to put a body into `Walk` in the first place. A short-duration
    /// `Walk` pool with two DISTINCT positions lets this test see the reroll actually happen (one
    /// clip finishes, `Instance::update` picks -- possibly the other one -- but stays `Action::Walk`
    /// either way) rather than falling back to `Stay`.
    #[test]
    fn a_walking_body_rerolls_within_the_walk_pool_instead_of_falling_back_to_stay() {
        let stay_pool = vec![Arc::new(constant_position_clip(0.0))];
        let walk_pool = vec![
            Arc::new(finishing_clip(500.0, 0.1)),
            Arc::new(finishing_clip(600.0, 0.1)),
        ];
        let Some((_device, queue, mut pass)) = build_test_pass_with_idle_pools(
            stay_pool,
            Vec::new(),
            walk_pool,
            Vec::new(),
            Vec::new(),
            [0.0, 0.0, 0.0],
            0.0,
            1,
        ) else {
            eprintln!("skip: no wgpu adapter");
            return;
        };
        pass.set_character_action(0, Action::Walk, 0.0);
        // The Walk clip's own duration (real time 0.05s) has long finished by the time the throttle
        // first allows a dispatch check (~0.333s); a few more `update` calls let
        // `MAX_CLIP_SWITCHES_PER_UPDATE`'s catch-up loop actually reroll at least once.
        pass.update(&queue, 0.5);
        pass.update(&queue, 1.0);
        let vertex = pass
            .character_world_vertices(0)
            .next()
            .expect("one instance, one vertex");
        assert!(
            (vertex.x - 501.0).abs() < 1e-2 || (vertex.x - 601.0).abs() < 1e-2,
            "a body left walking must keep playing a Walk-pool clip (500 or 600, +1 bind offset), \
             never fall back to Stay's x=0: got {vertex:?}"
        );
    }

    /// `should_restart`'s own no-op guard (module doc): requesting the SAME action a body is
    /// already playing must not restart its clip -- observed here as the sampled position staying
    /// on the clip's OWN mid-playback value (not snapped back to its start) after a repeated
    /// `set_character_action(Walk)` call, exactly the way a real walker
    /// (`crate::level::scene::GameScene`) pushes `Action::Walk` every single frame it is moving.
    #[test]
    fn repeating_the_same_action_request_does_not_restart_the_clip() {
        let stay_pool = vec![Arc::new(constant_position_clip(0.0))];
        // Long enough (6.7s real, at the shipped anispeed 1.5) that it does not finish/reroll within
        // this test's own timeline, isolating "did the repeated request itself restart it".
        let walk_pool = vec![Arc::new(moving_clip_of_duration(100.0, 10.0))];
        let Some((_device, queue, mut pass)) = build_test_pass_with_idle_pools(
            stay_pool,
            Vec::new(),
            walk_pool,
            Vec::new(),
            Vec::new(),
            [0.0, 0.0, 0.0],
            0.0,
            1,
        ) else {
            eprintln!("skip: no wgpu adapter");
            return;
        };
        pass.set_character_action(0, Action::Walk, 0.0);
        pass.update(&queue, 2.0);
        let mid_playback = pass
            .character_world_vertices(0)
            .next()
            .expect("one instance, one vertex");
        // A repeat request for the action already playing, at a LATER clock -- if this restarted
        // the clip, the very next sample would jump back toward the clip's OWN start (bone x near
        // 0) instead of continuing to advance from `mid_playback`.
        pass.set_character_action(0, Action::Walk, 2.0);
        pass.update(&queue, 2.1);
        let after_repeat = pass
            .character_world_vertices(0)
            .next()
            .expect("one instance, one vertex");
        assert!(
            after_repeat.x > mid_playback.x,
            "a repeated same-action request must not restart the clip (position must keep \
             advancing, not snap back toward its start): mid={mid_playback:?} \
             after_repeat={after_repeat:?}"
        );
    }

    /// M5.5c's own empty-pool fallback (mirroring `Lazy`'s, module doc): requesting `Action::Turn`
    /// against a body with no `turn_pool` at all must resolve to `Stay`, never panic or silently
    /// index an empty slice.
    #[test]
    fn requesting_turn_with_an_empty_turn_pool_falls_back_to_stay() {
        let stay_pool = vec![Arc::new(constant_position_clip(100.0))];
        let Some((_device, queue, mut pass)) = build_test_pass_with_idle_pools(
            stay_pool,
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            [0.0, 0.0, 0.0],
            0.0,
            1,
        ) else {
            eprintln!("skip: no wgpu adapter");
            return;
        };
        pass.update(&queue, 0.0);
        pass.set_character_action(0, Action::Turn, 0.0);
        pass.update(&queue, 0.6);
        let vertex = pass
            .character_world_vertices(0)
            .next()
            .expect("one instance, one vertex");
        assert!(
            (vertex.x - 101.0).abs() < 1e-2,
            "an empty Turn pool must fall back to Stay (bone x=100, +1 bind offset = 101), not \
             panic or read a different pool: got {vertex:?}"
        );
    }

    /// M13 (P1-16): the LAST link of the chain the user's symptom hangs on -- `Action::Shoot` and
    /// `Action::ShootRecoil` must actually play their OWN pools, not silently fall back to `Stay`.
    ///
    /// `crate::level::scene::GameScene::advance_active_shot` pushes these two actions (anim codes
    /// `12` and `13` of the disassembled `sub_545CF0` table); everything upstream of this test only
    /// proves they were ASKED for. This is the one that proves a different pose comes out.
    ///
    /// The pools are swapped in through `sub_449800`'s own seam ([`SkinPass::set_character_stance_pools`])
    /// rather than through a wider constructor, so no existing fixture changes shape.
    #[test]
    fn requesting_the_shoot_rows_plays_the_shoot_pools_and_not_stay() {
        let stay_pool = vec![Arc::new(constant_position_clip(0.0))];
        let Some((_device, queue, mut pass)) = build_test_pass_with_idle_pools(
            stay_pool.clone(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            [0.0, 0.0, 0.0],
            0.0,
            1,
        ) else {
            eprintln!("skip: no wgpu adapter");
            return;
        };
        pass.set_character_stance_pools(
            0,
            StancePools {
                stay: Arc::from(stay_pool),
                lazy: Arc::from(Vec::new()),
                walk: Arc::from(Vec::new()),
                run: Arc::from(Vec::new()),
                turn: Arc::from(Vec::new()),
                shoot: Arc::from(vec![Arc::new(constant_position_clip(300.0))]),
                shoot_recoil: Arc::from(vec![Arc::new(constant_position_clip(700.0))]),
                hurt: Arc::from(Vec::new()),
                fall: Arc::from(Vec::new()),
                death: Arc::from(Vec::new()),
            },
            0.0,
        );
        // Anim code 12: the weapon comes up.
        pass.set_character_action(0, Action::Shoot, 0.0);
        pass.update(&queue, 0.6);
        let vertex = pass
            .character_world_vertices(0)
            .next()
            .expect("one instance, one vertex");
        assert!(
            (vertex.x - 301.0).abs() < 1e-2,
            "Action::Shoot must play the Shoot pool (bone x=300, +1 bind offset), not Stay's 1: \
             got {vertex:?}"
        );
        // Anim code 13: the shot. A DIFFERENT pool again, and it is retriggerable
        // (`idle::RETRIGGERABLE_MASK`), which is what lets every bullet of a burst replay it.
        pass.set_character_action(0, Action::ShootRecoil, 0.6);
        pass.update(&queue, 1.2);
        let vertex = pass
            .character_world_vertices(0)
            .next()
            .expect("one instance, one vertex");
        assert!(
            (vertex.x - 701.0).abs() < 1e-2,
            "Action::ShootRecoil must play the Shoot Recoil pool (bone x=700, +1 bind offset): \
             got {vertex:?}"
        );
    }

    /// The move from `Action::Walk` back to `Action::Stay` (a real walker's own "arrived" moment,
    /// `crate::level::scene::GameScene::take_stopped_movement_action`) must also actually restart
    /// the Stay clip -- `Action::Stay` is in `idle::RETRIGGERABLE_MASK`, so this is the OTHER half
    /// of [`repeating_the_same_action_request_does_not_restart_the_clip`]'s guard: a genuinely
    /// different action always restarts (`idle::should_restart`'s own doc).
    #[test]
    fn stopping_a_walk_switches_back_to_the_distinct_stay_pool() {
        let stay_pool = vec![Arc::new(constant_position_clip(0.0))];
        let walk_pool = vec![Arc::new(constant_position_clip(500.0))];
        let Some((_device, queue, mut pass)) = build_test_pass_with_idle_pools(
            stay_pool,
            Vec::new(),
            walk_pool,
            Vec::new(),
            Vec::new(),
            [0.0, 0.0, 0.0],
            0.0,
            1,
        ) else {
            eprintln!("skip: no wgpu adapter");
            return;
        };
        pass.set_character_action(0, Action::Walk, 0.0);
        pass.update(&queue, 0.6);
        pass.set_character_action(0, Action::Stay, 0.6);
        pass.update(&queue, 1.2);
        let vertex = pass
            .character_world_vertices(0)
            .next()
            .expect("one instance, one vertex");
        assert!(
            (vertex.x - 1.0).abs() < 1e-2,
            "stopping must switch back to Stay (bone x=0, +1 bind offset = 1), not remain on \
             Walk's x=500: got {vertex:?}"
        );
    }

    // --- held item (M4 phase B, `sub_444CB0`) --------------------------------------------------

    /// The prop fixture's one vertex, in `Bip01 R Hand`'s local space -- non-zero on more than one
    /// axis so no axis-dropping mutation can pass by coincidence.
    const PROP_LOCAL: Vec3 = Vec3::new(0.5, 0.0, 0.0);
    /// A second prop's local offset — deliberately unequal to [`PROP_LOCAL`] on every axis, so a
    /// live prop swap is visible in the one vertex the fixture draws.
    const SECOND_PROP_LOCAL: Vec3 = Vec3::new(-0.25, 0.75, 0.4);
    /// Where the fixture body's `Bip01 R Hand` sits in model space. Deliberately NOT on the `+Z`
    /// axis: an off-axis bone position is what makes `objWorld ∘ bone` and `bone ∘ objWorld` give
    /// different answers under a rotation about `+Z` (they commute for a purely vertical offset,
    /// which would let a swapped-order mutation slip through).
    const HAND_BONE_POSITION: Vec3 = Vec3::new(0.3, 0.0, 1.2);
    /// Where the fixture body's OTHER bone sits -- far from [`HAND_BONE_POSITION`], so attaching
    /// the prop to the wrong bone is unmistakable.
    const OTHER_BONE_POSITION: Vec3 = Vec3::new(0.0, 0.0, -7.0);

    /// One piece, one vertex, weight `1.0` on a bone the caller names, at local offset
    /// [`PROP_LOCAL`] -- [`one_bone_one_vertex_mesh`] with the bone name and offset parameterized,
    /// which is exactly the shape every shipped weapon `.SKIN` has (one bone, `Bip01 R Hand`, one
    /// influence per vertex, weight 1.0 -- see `SkinMesh::rest_positions`' own doc).
    fn prop_mesh(bone: &str) -> SkinMesh {
        prop_mesh_at(bone, PROP_LOCAL)
    }

    /// ⭐ 2026-08-14 (round 3): [`prop_mesh`] with the local offset parameterized too, so a test can
    /// build a SECOND prop kind that is distinguishable from the first by where its one vertex
    /// lands — which is what proves [`SkinPass::set_held_kind`] really swapped the geometry rather
    /// than only the index.
    fn prop_mesh_at(bone: &str, local: Vec3) -> SkinMesh {
        let piece = SkinPiece {
            name: "prop_material".to_owned(),
            vertices: vec![SknVertex {
                position: [0.0; 3],
                normal: [0.0; 3],
                uv: [0.0, 0.0],
            }],
            indices: vec![0, 0, 0],
        };
        let mut bone_slots: [String; 5] = Default::default();
        bone_slots[0] = bone.to_owned();
        let skinning = Skinning {
            bucket_counts: [1, 0, 0, 0, 0],
            block_b: [0; 5],
            aux: 0,
            weight_blocks: [
                vec![vec![local.x, local.y, local.z, 1.0, 0.0]],
                vec![],
                vec![],
                vec![],
                vec![],
            ],
            binds: vec![BoneBind {
                bone_slots,
                pad0: 0,
                pad1: 0,
            }],
        };
        let skin = Skin {
            payload_size: 0,
            version: 0x8001,
            pieces: vec![piece],
            skinning,
        };
        SkinMesh::build(&skin).expect("valid prop fixture mesh")
    }

    /// A zero-duration clip carrying the body fixture's own bone (`"bone"`, at
    /// [`OTHER_BONE_POSITION`]) plus, when `with_hand` is set, a `Bip01 R Hand` bone at
    /// [`HAND_BONE_POSITION`]. Both have identity rotation, so a bone's `transform_point` is a
    /// plain `local + position` and the expected value below can be written out by hand.
    ///
    /// `with_hand: false` is the shipped `mor_*` case (a clip with no hand track at all).
    fn body_clip_with_hand(with_hand: bool) -> Clip {
        let identity_track = |position: Vec3| Track {
            rotation: vec![RotationKey {
                time: 0.0,
                x: 0.0,
                y: 0.0,
                z: 0.0,
                w: 1.0,
            }],
            position: vec![PositionKey {
                time: 0.0,
                x: position.x,
                y: position.y,
                z: position.z,
            }],
        };
        let mut bones = vec![SkelBone {
            name: "bone".to_owned(),
            track: identity_track(OTHER_BONE_POSITION),
        }];
        if with_hand {
            bones.push(SkelBone {
                // Deliberately not the exact capitalization `HELD_ITEM_BONE` spells: the lookup is
                // case-insensitive on purpose (`Pose::index_of`), and the shipped corpus needs it.
                name: "BIP01 R HAND".to_owned(),
                track: identity_track(HAND_BONE_POSITION),
            });
        }
        Clip::from_skel(Skel {
            version: 0x8001,
            root: Track::default(),
            bones,
        })
    }

    /// A two-kind, one-instance [`SkinPass`]: kind 0 is the body ([`one_bone_one_vertex_mesh`]),
    /// kind 1 the prop, held by the single instance.
    fn build_held_test_pass(
        prop_bone: &str,
        with_hand: bool,
        position: [f32; 3],
        facing_degrees: f32,
    ) -> Option<(wgpu::Device, wgpu::Queue, SkinPass)> {
        let (device, queue) = test_device()?;
        let camera_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("test camera layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let texture = DecodedTexture::checkerboard();
        let kinds = vec![
            SkinKindSetup {
                mesh: Arc::new(one_bone_one_vertex_mesh()),
                materials: vec![SkinMaterialSetup {
                    name: "test_material",
                    texture: &texture,
                    blend: BlendMode::Opaque,
                    alpha_test: None,
                }],
            },
            SkinKindSetup {
                mesh: Arc::new(prop_mesh(prop_bone)),
                materials: vec![SkinMaterialSetup {
                    name: "prop_material",
                    texture: &texture,
                    blend: BlendMode::Opaque,
                    alpha_test: None,
                }],
            },
            // ⭐ 2026-08-14 (round 3): kind 2 -- a SECOND prop nobody holds at construction, so
            // its `rest` geometry is deliberately NOT built by `create_with_idle_pools`.
            // `SkinPass::set_held_kind` has to build it on first use, and a body swapped onto it
            // has to draw at `SECOND_PROP_LOCAL` rather than at [`PROP_LOCAL`].
            SkinKindSetup {
                mesh: Arc::new(prop_mesh_at(prop_bone, SECOND_PROP_LOCAL)),
                materials: vec![SkinMaterialSetup {
                    name: "second_prop_material",
                    texture: &texture,
                    blend: BlendMode::Opaque,
                    alpha_test: None,
                }],
            },
        ];
        let instances = vec![IdleInstanceSetup {
            base: SkinInstanceSetup {
                kind: 0,
                clip_pool: Arc::from(vec![Arc::new(body_clip_with_hand(with_hand))]),
                position,
                facing_degrees,
                rng_seed: 1,
            },
            lazy_pool: Arc::from(Vec::new()),
            walk_pool: Arc::from(Vec::new()),
            run_pool: Arc::from(Vec::new()),
            turn_pool: Arc::from(Vec::new()),
            shoot_pool: Arc::from(Vec::new()),
            shoot_recoil_pool: Arc::from(Vec::new()),
            hurt_pool: Arc::from(Vec::new()),
            fall_pool: Arc::from(Vec::new()),
            death_pool: Arc::from(Vec::new()),
            held_kind: Some(1),
        }];
        let pass = SkinPass::create_with_idle_pools(
            &device,
            &queue,
            SkinPassSetup {
                camera_layout: &camera_layout,
                color_format: wgpu::TextureFormat::Rgba8Unorm,
                depth_format: wgpu::TextureFormat::Depth32Float,
            },
            kinds,
            instances,
        );
        Some((device, queue, pass))
    }

    /// `sub_444CB0`'s whole chain, end to end: a held prop's world position is
    /// `objWorld ∘ boneMatrix ∘ localPoint`, with nothing else in it.
    ///
    /// Every factor is non-trivial and non-commuting, which is the point -- this one assertion is
    /// what the three mutations in the tests' own names would each break:
    /// * dropping the bone matrix (placing the prop by `objWorld` alone) loses the `1.2` in `z`;
    /// * swapping the composition order (`bone ∘ objWorld`) leaves `x` at `10.3` instead of `10.0`,
    ///   because [`HAND_BONE_POSITION`] is off the rotation axis;
    /// * reading the on-disk vertex position instead of the influence offsets loses
    ///   [`PROP_LOCAL`], i.e. `0.5` of `y` after the 90-degree facing.
    #[test]
    fn a_held_prop_lands_at_objworld_times_bonematrix_times_its_local_offset() {
        let position = [10.0, 20.0, 30.0];
        let facing_degrees = 90.0;
        let Some((_device, queue, mut pass)) =
            build_held_test_pass(HELD_ITEM_BONE_FIXTURE, true, position, facing_degrees)
        else {
            eprintln!("skip: no wgpu adapter");
            return;
        };
        pass.update(&queue, 0.0);

        // Written out from the fixture's own numbers rather than by calling the code under test:
        // identity bone rotation makes `transform_point` a plain add, and the object matrix is a
        // rotation about `+Z` then a translation.
        let expected = Quat::from_rotation_z(facing_degrees.to_radians())
            * (HAND_BONE_POSITION + PROP_LOCAL)
            + Vec3::from(position);
        let got = pass
            .held_prop_world_vertices(0)
            .next()
            .expect("the one instance holds the one-vertex prop");
        assert!(
            (got - expected).length() < 1e-4,
            "held prop must land at objWorld * bone * local = {expected:?}, got {got:?}"
        );
    }

    /// The bone is `"Bip01 R Hand"` and nothing else. The prop's OWN bone name is irrelevant to
    /// where it lands (`sub_444CB0` hardcodes the wielder's bone; the prop mesh is only ever
    /// unposed geometry here), so naming it something else must not move the result -- a mutation
    /// that "helpfully" bound the prop mesh to the body's pose by name would send this fixture's
    /// prop to [`OTHER_BONE_POSITION`] instead.
    #[test]
    fn a_held_props_own_bone_name_does_not_choose_the_attachment_bone() {
        let position = [10.0, 20.0, 30.0];
        let facing_degrees = 90.0;
        let Some((_device, queue, mut pass)) =
            build_held_test_pass("bone", true, position, facing_degrees)
        else {
            eprintln!("skip: no wgpu adapter");
            return;
        };
        pass.update(&queue, 0.0);
        let expected = Quat::from_rotation_z(facing_degrees.to_radians())
            * (HAND_BONE_POSITION + PROP_LOCAL)
            + Vec3::from(position);
        let got = pass
            .held_prop_world_vertices(0)
            .next()
            .expect("the one instance holds the one-vertex prop");
        assert!(
            (got - expected).length() < 1e-4,
            "a prop whose own bone is called \"bone\" must still hang off the WIELDER's \
             {HELD_ITEM_BONE_FIXTURE:?}: expected {expected:?}, got {got:?}"
        );
    }

    /// A body whose current clip carries no `Bip01 R Hand` track (the shipped `mor_*` clips) draws
    /// no prop at all, rather than one collapsed onto the body's own origin.
    #[test]
    fn a_body_whose_clip_has_no_hand_bone_draws_no_prop() {
        let Some((_device, queue, mut pass)) =
            build_held_test_pass(HELD_ITEM_BONE_FIXTURE, false, [10.0, 20.0, 30.0], 90.0)
        else {
            eprintln!("skip: no wgpu adapter");
            return;
        };
        pass.update(&queue, 0.0);
        assert_eq!(
            pass.held_prop_world_vertices(0).count(),
            0,
            "a clip with no {HELD_ITEM_BONE_FIXTURE:?} must leave the prop undrawn"
        );
        // The BODY itself still draws -- the missing hand bone is not a reason to drop its owner.
        assert_eq!(pass.character_world_vertices(0).count(), 1);
    }

    /// The prop mesh, textures and index buffers are per KIND, never per body: `held_prop_stats`
    /// counts per-body staging (which is genuinely per body) while `stats` keeps reporting only the
    /// bodies. Guards the "49 models for 434 bodies" budget from a future edit that gave each body
    /// its own copy of the mesh.
    #[test]
    fn held_prop_stats_count_bodies_and_their_prop_vertices() {
        let Some((_device, queue, mut pass)) =
            build_held_test_pass(HELD_ITEM_BONE_FIXTURE, true, [0.0, 0.0, 0.0], 0.0)
        else {
            eprintln!("skip: no wgpu adapter");
            return;
        };
        pass.update(&queue, 0.0);
        assert_eq!(pass.held_prop_stats(), (1, 1));
        // The prop's own kind is NOT an extra body: `stats` counts instances, and there is one.
        assert_eq!(pass.stats().0, 1);
    }

    /// ⭐ 2026-08-14 (round 3) — the GPU half of "the model in the hand follows the ACTIVE item"
    /// (`sub_548020`, [ДИЗ] `0x548098 push 0x305` / `0x54809F call 0x516A10`).
    ///
    /// Three separate facts:
    /// 1. the swap is REAL geometry, not a relabelled index — the one drawn vertex moves from
    ///    [`PROP_LOCAL`] to [`SECOND_PROP_LOCAL`], through the same `objWorld ∘ bone` chain;
    /// 2. a prop nobody held at construction (kind 2, whose `rest` was never built) works anyway —
    ///    [`SkinPass::set_held_kind`] builds it on first use;
    /// 3. `None` empties the hand outright, which is `sub_548020`'s own no-active-item arm.
    #[test]
    fn the_held_prop_can_be_swapped_after_construction() {
        let position = [10.0, 20.0, 30.0];
        let facing_degrees = 90.0;
        let Some((device, queue, mut pass)) =
            build_held_test_pass(HELD_ITEM_BONE_FIXTURE, true, position, facing_degrees)
        else {
            eprintln!("skip: no wgpu adapter");
            return;
        };
        pass.update(&queue, 0.0);
        assert_eq!(pass.held_kind(0), Some(1), "built holding kind 1");

        let place = |local: Vec3| {
            Quat::from_rotation_z(facing_degrees.to_radians()) * (HAND_BONE_POSITION + local)
                + Vec3::from(position)
        };
        let first = pass
            .held_prop_world_vertices(0)
            .next()
            .expect("the body holds the one-vertex prop");
        assert!((first - place(PROP_LOCAL)).length() < 1e-4);

        // 1 + 2: onto a kind nobody has ever held.
        pass.set_held_kind(&device, 0, Some(2));
        assert_eq!(pass.held_kind(0), Some(2));
        pass.update(&queue, 0.0);
        let second = pass
            .held_prop_world_vertices(0)
            .next()
            .expect("the swapped-in prop draws");
        assert!(
            (second - place(SECOND_PROP_LOCAL)).length() < 1e-4,
            "the swapped prop must draw its OWN geometry, got {second:?}"
        );
        assert!(
            (second - first).length() > 1e-3,
            "a swap that changed nothing on screen is the defect, not the fix"
        );

        // 3: the empty hand.
        pass.set_held_kind(&device, 0, None);
        assert_eq!(pass.held_kind(0), None);
        pass.update(&queue, 0.0);
        assert_eq!(pass.held_prop_world_vertices(0).count(), 0);

        // ...and back again, from nothing, for a body that is currently holding nothing at all.
        pass.set_held_kind(&device, 0, Some(1));
        pass.update(&queue, 0.0);
        let back = pass
            .held_prop_world_vertices(0)
            .next()
            .expect("an empty hand can be filled again");
        assert!((back - place(PROP_LOCAL)).length() < 1e-4);
    }

    /// Spelled differently from [`crate::model::attachment::HELD_ITEM_BONE`] on purpose: the tests
    /// above assert on the bone the ENGINE hardcodes, and importing the constant would make a
    /// mutation that changed it invisible here. Kept equal by
    /// [`the_fixture_names_the_same_bone_the_engine_hardcodes`].
    const HELD_ITEM_BONE_FIXTURE: &str = "Bip01 R Hand";

    #[test]
    fn the_fixture_names_the_same_bone_the_engine_hardcodes() {
        assert_eq!(HELD_ITEM_BONE_FIXTURE, attachment::HELD_ITEM_BONE);
    }

    // -----------------------------------------------------------------------------------------
    // KDR-41: the `Death` row. A dead body plays its own death cell, the variant chosen ONCE on
    // the logic side replays through restorations, and an empty cell degrades to `Stay`.
    // -----------------------------------------------------------------------------------------

    /// One stance row whose `Death` cell carries a distinct pose (bone x=400) against the stay
    /// pool's own (x=0); every other cell is empty, like most shipped rows are.
    fn build_pass_with_death_pool(
        death_pool: Vec<Arc<Clip>>,
        rng_seed: u32,
    ) -> Option<(wgpu::Device, wgpu::Queue, SkinPass)> {
        let (device, queue, mut pass) = build_test_pass(
            vec![Arc::new(constant_position_clip(0.0))],
            [0.0, 0.0, 0.0],
            0.0,
            rng_seed,
        )?;
        pass.set_character_stance_pools(
            0,
            StancePools {
                stay: Arc::from(vec![Arc::new(constant_position_clip(0.0))]),
                lazy: Arc::from(Vec::new()),
                walk: Arc::from(Vec::new()),
                run: Arc::from(Vec::new()),
                turn: Arc::from(Vec::new()),
                shoot: Arc::from(Vec::new()),
                shoot_recoil: Arc::from(Vec::new()),
                hurt: Arc::from(Vec::new()),
                fall: Arc::from(Vec::new()),
                death: Arc::from(death_pool),
            },
            0.0,
        );
        Some((device, queue, pass))
    }

    /// KDR-41: the death strategy's last order (`[ДИЗ 0x5823B0..0x5823B9]`, anim code 3) must put
    /// a body INTO its death cell, not leave it on the standing idle. The vertex must come out of
    /// the `Death` pool's clip (x=400, +1 bind offset), not `Stay`'s (x=0). A mutation dropping
    /// the `Action::Death` arm from [`Instance::pool_for`] plays `Stay` here and goes red.
    #[test]
    fn a_dead_body_plays_the_death_pool_and_not_stay() {
        let Some((_device, queue, mut pass)) =
            build_pass_with_death_pool(vec![Arc::new(constant_position_clip(400.0))], 1)
        else {
            eprintln!("skip: no wgpu adapter");
            return;
        };
        pass.set_character_action_clip(0, Action::Death, 0.0, Some(0));
        pass.update(&queue, 0.1);
        let vertex = pass
            .character_world_vertices(0)
            .next()
            .expect("one instance, one vertex");
        assert_eq!(
            pass.character_clip(0),
            Some((Action::Death, 0)),
            "тело должно играть строку Death, а не запасную Stay"
        );
        assert!(
            (vertex.x - 401.0).abs() < 1e-2,
            "Action::Death must play the Death pool (bone x=400, +1 bind offset), not Stay's 1: \
             got {vertex:?}"
        );
    }

    /// KDR-41, fact 6: the original keeps the CHOSEN clip variant on the entity (`+0x160`,
    /// `[ДИЗ 0x44A107..0x44A10E]`), so a rebuild replays it; the port carries it across BOTH
    /// switch seams. The pinned index must win over the instance's own roll even when the roll
    /// would have chosen differently (`rng_seed: 4` rolls clip 0 first on a three-clip pool --
    /// hand-pinned by the `None` arm's assertion). A request or a restore that ignores
    /// `fixed_clip` re-rolls and lands on clip 0, not the pinned 2: red.
    #[test]
    fn a_pinned_death_clip_wins_over_the_instance_roll_in_both_seams() {
        let death_pool = vec![
            Arc::new(constant_position_clip(400.0)),
            Arc::new(constant_position_clip(500.0)),
            Arc::new(constant_position_clip(600.0)),
        ];
        let Some((_device, queue, mut pass)) = build_pass_with_death_pool(death_pool, 4) else {
            eprintln!("skip: no wgpu adapter");
            return;
        };
        // The death order with the logic side's pinned variant: exactly clip 2, on the FIRST
        // (cross-faded, `sub_448B40`-shaped) switch.
        pass.set_character_action_clip(0, Action::Death, 0.0, Some(2));
        pass.update(&queue, 0.1);
        assert_eq!(
            pass.character_clip(0),
            Some((Action::Death, 2)),
            "заказ смерти обязан играть ВЫБРАННЫЙ клип, а не бросать жребий инстанса"
        );
        let vertex = pass
            .character_world_vertices(0)
            .next()
            .expect("one instance, one vertex");
        assert!((vertex.x - 601.0).abs() < 1e-2, "got {vertex:?}");
        // Sanity for the discriminator below: THIS body's own roll (seed 4) lands on clip 0.
        pass.restore_character_action(0, Action::Death, 1.0, None);
        pass.update(&queue, 1.1);
        assert_eq!(
            pass.character_clip(0),
            Some((Action::Death, 0)),
            "the un-pinned roll must differ from the pinned variant, or this proves nothing"
        );
        // The rebuild-style restore with the pinned variant again: exactly clip 2 again.
        pass.restore_character_action(0, Action::Death, 5.0, Some(2));
        pass.update(&queue, 5.1);
        assert_eq!(
            pass.character_clip(0),
            Some((Action::Death, 2)),
            "труп обязан переиграть ВЫБРАННЫЙ клип смерти, а не перебросить жребий"
        );
    }

    /// The recorded degradation: an EMPTY death cell (the shipped `Suit` block's blank `Death`
    /// string; the original's `sub_44A000` leaves an empty cell playing nothing) resolves the
    /// death order to `Stay` and freezes there. A pin picked from a NON-EMPTY cell must not
    /// panic the render path when it arrives against the degraded row, either.
    #[test]
    fn an_empty_death_cell_degrades_to_stay_and_a_foreign_pin_does_not_panic() {
        let Some((_device, queue, mut pass)) = build_pass_with_death_pool(Vec::new(), 1) else {
            eprintln!("skip: no wgpu adapter");
            return;
        };
        pass.set_character_action_clip(0, Action::Death, 0.0, Some(0));
        pass.update(&queue, 0.1);
        assert_eq!(
            pass.character_clip(0).map(|(action, _)| action),
            Some(Action::Stay),
            "пустая death-ячейка обязана отфолбэкаться на Stay (записанная деградация)"
        );
        // The same order through the restore seam, pin still out of range for the fallback pool:
        // degradation, not a panic.
        pass.restore_character_action(0, Action::Death, 2.0, Some(3));
        pass.update(&queue, 2.1);
        assert_eq!(
            pass.character_clip(0).map(|(action, _)| action),
            Some(Action::Stay)
        );
    }
}
