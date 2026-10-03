//! Материалы подготовленного уровня: гало, сетка, тени, частицы, кожа, расставленные предметы, виды персонажей.

use super::*;

/// The shipped `halo` material, reduced to what the halo pass needs.
#[derive(Debug, Clone, PartialEq)]
pub struct HaloMaterial {
    pub texture: DecodedTexture,
    pub blend: BlendMode,
}

/// One of the four tactical hex overlay materials: `joint_grid`/`path_grid`/`land_grid`/
/// `front_grid`, all defined in the SAME `Shaders.sys/effects.shader` as [`HaloMaterial`] and
/// [`ParticleMaterial`] (`level/grid_pass.rs`'s own module doc). Every shipped one is `blendfunc
/// blend` with no `rgbGen`, so `blend` is the only field this reduces to.
#[derive(Debug, Clone, PartialEq)]
pub struct GridLayerMaterial {
    pub texture: DecodedTexture,
    pub blend: BlendMode,
}

/// A level's whole tactical hex overlay material set -- one slot per layer, `None` when
/// that layer's material or texture did not resolve (the level still renders, just without that
/// one layer, the same tolerant contract [`HaloMaterial`]/[`ParticleMaterial`] already have).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GridMaterials {
    pub path: Option<GridLayerMaterial>,
    pub front: Option<GridLayerMaterial>,
    pub joint: Option<GridLayerMaterial>,
    pub land: Option<GridLayerMaterial>,
    /// `purewhite` (`shaders.sys/shaders.shader`, НЕ effects.shader) —
    /// белые контуры зон видимости `sub_443FA0`. Отдельный слот того же пасса меток.
    pub contour: Option<GridLayerMaterial>,
}

impl GridMaterials {
    #[must_use]
    pub(super) fn is_empty(&self) -> bool {
        self.path.is_none()
            && self.front.is_none()
            && self.joint.is_none()
            && self.land.is_none()
            && self.contour.is_none()
    }

    /// The four layers in [`super::grid_pass`]'s own SLOT order (`SLOT_PATH`, `SLOT_FRONT`,
    /// `SLOT_JOINT`, `SLOT_LAND`), paired with each layer's shader name -- the ONE place slot-index
    /// <-> field correspondence is written down for the MATERIAL side, mirroring
    /// [`GridOverlayLayers::slots`] on the content side. `GpuLevel::create` goes through this
    /// instead of hand-writing `layers[SLOT_PATH] = ...; layers[SLOT_FRONT] = ...` four times --
    /// review found that repetition (this method, `GpuLevel::create`'s old body, and
    /// `GridPass::update`'s own array literal) was three UNENFORCED copies of the same mapping,
    /// where transposing two lines in any one of them would silently draw `front`'s texture on
    /// `path`'s hexes with no test failing.
    pub(super) fn slots(&self) -> [(&Option<GridLayerMaterial>, &'static str); 4] {
        let mut slots: [(&Option<GridLayerMaterial>, &'static str); 4] = [
            (&self.path, "path_grid"),
            (&self.path, "path_grid"),
            (&self.path, "path_grid"),
            (&self.path, "path_grid"),
        ];
        slots[SLOT_PATH] = (&self.path, "path_grid");
        slots[SLOT_FRONT] = (&self.front, "front_grid");
        slots[SLOT_JOINT] = (&self.joint, "joint_grid");
        slots[SLOT_LAND] = (&self.land, "land_grid");
        slots
    }
}

/// The shipped `person_complex_shadow` material (`level/shadow_pass.rs`'s own module doc), reduced
/// to what [`super::shadow_pass::ShadowPass`] needs -- which is only its blend state: the shipped
/// stage's own map is the placeholder `_absent_`, and `ComplexShadow` rasterizes each body's
/// silhouette texture itself every rebuild rather than sampling a shipped sprite.
#[derive(Debug, Clone, PartialEq)]
pub struct ShadowMaterial {
    pub blend: BlendMode,
    /// `system.video.shadowrate` (`crate::core::config::VideoConfig::shadow_rate`), carried here
    /// rather than as a separate [`PreparedLevel`] field since it is only ever consumed alongside
    /// this material, by the one pass this material is for.
    pub shadow_rate: f32,
}

/// One placed particle system and the material its sprites draw with.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedParticles {
    /// The system's own name in `3DEffects.txt` (`small_flame`, `firefly`, ...), carried for
    /// diagnostics and capture output; the simulation itself does not need it.
    pub system_name: String,
    pub system: ParticleSystem,
    /// Index into [`PreparedLevel::particle_materials`], validated by
    /// [`PreparedLevel::validate`].
    pub material: usize,
}

/// One particle material out of `Shaders.sys/effects.shader`, reduced to what a sprite pass needs.
///
/// The five shipped ones differ in all three fields, so none of them may be assumed: `fire` is
/// `src_alpha one` over `rgbGen vertex`, `fire_fly` is `add`, `heavy_smoke`/`vapour` are ordinary
/// `blend` with `alphaGen vertex`, and `smoke` adds `alphafunc gt0` on top of that.
#[derive(Debug, Clone, PartialEq)]
pub struct ParticleMaterial {
    /// The material's name in the shader file, so the renderer can key its pipelines by something
    /// stable and a diagnostic can say which material it means.
    pub name: String,
    pub texture: DecodedTexture,
    pub blend: BlendMode,
    /// `alphaFunc`'s discard threshold, in the same "keep when `alpha > threshold`" form
    /// [`MaterialState::alpha_test`] uses. Only `smoke` ships one.
    pub alpha_test: Option<f32>,
}

/// One `.SKIN` piece's material, reduced to what [`super::skin_pass::SkinPass`] needs: the base
/// stage only (`ShaderDef::base_material`/`material_state`, resolved against
/// `Shaders.sys/units.shader`) -- this milestone deliberately does not draw a `$lightmap` stage
/// for a character (it has no lightmap UVs and the level atlas would be the wrong light anyway)
/// or a `tcGen reflection` stage (`hacker_glass_shad`'s glass panel); see
#[derive(Debug, Clone, PartialEq)]
pub struct SkinPieceMaterial {
    /// Index into [`PreparedLevel::textures`] -- the SAME deduplicated pool the level's own draws
    /// index into (`PreparedLevel::with_characters`'s doc), not an owned copy: several bodies
    /// sharing a [`CharacterKind`], or a skin whose own pieces reuse one texture file, never hold
    /// more than one copy of that texture's bytes **on the CPU**.
    ///
    /// **That is a statement about host memory only (M4-review correction).** On the GPU,
    /// `super::skin_pass::KindPiece::create` calls `create_texture` + `write_texture` once per
    /// `(kind, piece)` pair, so two pieces resolving to the SAME index here still upload two
    /// copies. Today that costs nothing measurable -- on every one of the 31 shipped levels the
    /// held-prop `(kind, piece)` pairs map to exactly as many DISTINCT texture indices as there
    /// are pairs (149 pairs corpus-wide, no level with a repeat) -- but that is a property of the
    /// shipped data, not of this design, and a skin whose pieces shared one texture would pay for
    /// it twice.
    pub texture: usize,
    pub blend: BlendMode,
    /// `alphaFunc`'s discard threshold, same convention as [`ParticleMaterial::alpha_test`].
    pub alpha_test: Option<f32>,
}

/// One distinct skin+material set the level's population needs. Several
/// [`PlacedCharacterInstance`]s index into the SAME [`CharacterKind`] when they share a skin
/// (`crate::level::scene::load_population` deduplicates by normalized skin path), which is what
/// lets [`GpuLevel`] build one pipeline/bind-group/index-buffer per KIND rather than per body --
/// see `oracle/KNOWN_DIVERGENCES.md`'s M4.6 entry.
///
/// Unlike [`PreparedDraw`] this is not pre-tessellated geometry: [`Self::mesh`]'s vertex
/// positions are an accumulator ([`SkinMesh`]'s own doc), rebuilt every frame by
/// [`super::skin_pass::SkinPass`] from whichever clip a given instance is currently playing. So
/// this struct carries the INPUTS to that per-frame deformation, not its output.
#[derive(Clone, Debug, PartialEq)]
pub struct CharacterKind {
    pub mesh: Arc<SkinMesh>,
    /// Parallel to `mesh.pieces()`, same order and length ([`PreparedLevel::validate`] checks
    /// this).
    pub materials: Vec<SkinPieceMaterial>,
}

/// Материал одного куска скина ЛЕЖАЩЕГО ПРЕДМЕТА — то же, что
/// [`SkinPieceMaterial`], но текстура несёт СВОИ байты (`Arc`), а не индекс в пуле уровня:
/// скины предметов заводятся лениво, во время игры (дроп с трупа), в неизменяемый слепок
/// [`PreparedLevel`] их не положить.
#[derive(Clone, Debug)]
pub struct ScatteredItemMaterial {
    /// Имя материала куска — только для подписи GPU-объектов и диагностики.
    pub name: String,
    pub texture: Arc<DecodedTexture>,
    pub blend: BlendMode,
    pub alpha_test: Option<f32>,
}

/// Один вид лежащего предмета — скин `Animations/skins/items/<item_model>.skin`
/// (`[ДИЗ 0x40F350]`: ScatteredItem::ctor грузит его тем же загрузчиком `sub_43BF40`, что и
/// проп в руке; скелет `Animations/anims/items/item.skel` общий, промах — fallback
/// `What_is.skin`). Предметы на shipped-скинах однотонные, так что геометрия — rest-позиции
/// меша под одной матрицей, ровно как у пропа в руке; отдельного скиннинга нет.
#[derive(Clone)]
pub struct ScatteredItemKind {
    /// Ключ дедупликации — разрешённый логический путь скина в нижнем регистре.
    pub key: String,
    pub mesh: Arc<SkinMesh>,
    /// Parallel to `mesh.pieces()`, same order and length.
    pub materials: Vec<ScatteredItemMaterial>,
}

impl PartialEq for ScatteredItemKind {
    /// По ключу: одна и та же цель — не перестраивать GPU-ресурсы дважды.
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl std::fmt::Debug for ScatteredItemKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScatteredItemKind")
            .field("key", &self.key)
            .field("pieces", &self.mesh.pieces().len())
            .finish_non_exhaustive()
    }
}

/// ОДНА нарисованная модель лежащего предмета этого кадра — точная копия
/// оригинального `ScatteredItem` (`+0x08..+0x18`, `[ДИЗ 0x40F350..0x40F632]`): позиция
/// (z посажен на «пол + 0.1»), случайный поворот `rand01()*100` и случайный масштаб
/// `1.0 + rand01()` (оба броска — ГПСЧ сцены при первом рисовании предмета; у оригинала
/// те же формулы на `rand()` CRT, значения расходятся бросок в бросок — `KNOWN_DIVERGENCES`).
/// Смысл полей `+0x14`/`+0x18` («поворот», «масштаб») — [ВЫВ] разведки: формулы сняты
/// дизассемблером, но потребитель полей не найден (UNRESOLVED аудита); других float-полей
/// у `ScatteredItem` нет.
#[derive(Clone, Debug, PartialEq)]
pub struct ScatteredItemDraw {
    /// Ключ вида ([`ScatteredItemKind::key`]); вид, которого в кадре нет, рисуется первым
    /// появившимся (сцена разрешает ключи в виды до пуша).
    pub kind: String,
    pub position: [f32; 3],
    pub rotation_degrees: f32,
    /// Наклон летящего обломка вокруг мировой Y (тангаж) и мировой X (крен),
    /// градусы — как [`Self::rotation_degrees`]. Лежащие предметы несут нули и рисуются
    /// прежней матрицей `T·Rz·S`; обломок в полёте кувыркается по всем трём осям
    /// (`T·Rz·Ry·Rx·S`, [`super::skin_pass::SkinPass::set_scattered_items`]).
    pub tilt_y_degrees: f32,
    pub tilt_x_degrees: f32,
    pub scale: f32,
}

/// One placed, animated body: one entry of `crate::logic::spawn_runtime::populate`'s
/// result, resolved to a drawable skin/clip-pool by `crate::level::scene::load_population`.
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedCharacterInstance {
    /// Index into [`PreparedLevel::character_kinds`].
    pub kind: usize,
    /// This body's `(SimpleStand, Freehands, Stay)` cell -- the default idle action (
    /// `crate::level::skin_pass`'s module doc's "Idle dispatch" section). One clip is picked
    /// uniformly at random when the body is created, and again every time the currently-playing
    /// one finishes (`sub_44A000`) -- never empty: [`PreparedLevel::validate`] rejects an instance
    /// with nothing to play (`crate::level::scene::load_population` falls back to
    /// [`Self::lazy_clip_pool`] first, when a species' own `Stay` cell is blank in the data).
    pub clip_pool: Arc<[Arc<Clip>]>,
    /// This body's `(SimpleStand, Freehands, Lazy)` cell -- the occasional fidget
    /// `crate::logic::idle::dispatch`'s `Stay -> Lazy` roll switches into. May be empty (a species
    /// whose `Lazy` cell is blank in the data); unlike [`Self::clip_pool`] this is never validated
    /// non-empty, since a body that never fidgets is still a fully playable body.
    pub lazy_clip_pool: Arc<[Arc<Clip>]>,
    /// c: this body's `(SimpleStand, class, Walk)` cell -- what a live walker (`crate::level::
    /// scene::GameScene`'s `ActiveMovement`) switches into while this body is actually walking a
    /// route (`crate::level::skin_pass::Instance::request_action`). May be empty, same "never
    /// silently invented, just never entered" contract as [`Self::lazy_clip_pool`] -- see
    /// `crate::level::skin_pass::IdleInstanceSetup::walk_pool`'s own doc for why an empty pool here
    /// never actually reaches a walking body in practice (`crate::level::scene::load_population`
    /// refuses to start a walk without a non-empty one).
    pub walk_clip_pool: Arc<[Arc<Clip>]>,
    /// This body's `(SimpleStand, class, Run)` cell -- the row a walker plays instead of
    /// [`Self::walk_clip_pool`] while its own `crate::level::scene::PopulationPlacement::gait` is
    /// `crate::logic::movepoints::Gait::Run`. Frequently empty (10 of the 37 shipped species carry
    /// no `Run` clips at all, and `Autocannon`/`Rocket` columns are blank in almost every species
    /// that does); a body whose pool is empty simply can never be put into `Gait::Run` at all
    /// (`crate::logic::movepoints::can_run`), so this pool being empty and the body running are
    /// mutually exclusive by construction, not by luck.
    pub run_clip_pool: Arc<[Arc<Clip>]>,
    /// c: this body's `(SimpleStand, class, Turn)` cell -- what the same live walker switches
    /// into while turning in place before its first step. May be empty, same fallback-to-`Stay`
    /// contract as [`Self::walk_clip_pool`].
    pub turn_clip_pool: Arc<[Arc<Clip>]>,
    /// M13 (P1-16): this body's `(SimpleStand, class, Shoot)` cell -- the row `ShootActivity` plays
    /// as the weapon comes up (anim code `12`). Same fallback-to-`Stay` contract as
    /// [`Self::walk_clip_pool`].
    pub shoot_clip_pool: Arc<[Arc<Clip>]>,
    /// M13 (P1-16): this body's `(SimpleStand, class, Shoot Recoil)` cell -- **the shot**, anim code
    /// `13`, once per bullet. Nothing in the port asked for it before M13, which is exactly why a
    /// firing body did not move on screen.
    pub shoot_recoil_clip_pool: Arc<[Arc<Clip>]>,
    /// Ранения: this body's `(stance, class, Hurt)` cell -- the row the damager
    /// (`sub_584D60`) orders OVER the body's current motion when a bullet lands and the body
    /// survives (anim code `4`, the "фигурка качается" clip). May be empty -- the same "may be
    /// blank, falls back to Stay" contract as every pool above; crouched blocks of the shipped
    /// species carry `-`.
    pub hurt_clip_pool: Arc<[Arc<Clip>]>,
    /// Тяжёлое ранение: `(stance, class, Fall)` cell -- anim code `7`, the same damager's
    /// answer when the physical-slot damage total exceeds 40 (`damage::hit_reaction`). May be
    /// empty, like its neighbour.
    pub fall_clip_pool: Arc<[Arc<Clip>]>,
    /// This body's `(stance, class, Death)` cell -- the row the death strategy plays as
    /// the body's last animation order (anim code `3`, `crate::logic::shoot_activity::ANIM_DEATH`).
    /// May be empty -- the same "may be blank, falls back to Stay" contract as every pool above;
    /// `oracle/KNOWN_DIVERGENCES.md` records what the fallback means for a corpse.
    pub death_clip_pool: Arc<[Arc<Clip>]>,
    /// World-space placement, copied verbatim from `Grid::hexes[hex].center`.
    pub position: [f32; 3],
    /// World-space rotation about the world's `+Z` axis, in DEGREES -- the body's STORED facing
    /// ([`crate::logic::facing`]'s own invariant, `sub_449660`: the world matrix is literally
    /// `RotZ(stored)`, which is what this field feeds), copied verbatim from
    /// `crate::logic::spawn_runtime::PlacedCharacter::facing_degrees` -- the shipped `direction`
    /// cell's clock hour was converted back at TOKENIZE time, where the original converts it
    /// (`sub_54A140`'s `-(h + 6) * 30`, disassembled -- NOT the "hour times 30" this port assumed
    /// until `docs/bugs/2026-08-04-walking-sideways.md`). The direction the body LOOKS is
    /// [`crate::logic::facing::forward`] of this angle, a quarter turn away from it; nothing that
    /// derives a direction from this field may open-code that quarter turn.
    pub facing_degrees: f32,
    /// Deterministic per-body seed for [`Self::clip_pool`]'s re-picks (`crate::logic::rng::Lehmer`)
    /// -- drawn once, at population time, from the SAME stream that placed this body, so a
    /// capture/test reproduces which clip plays without needing to replay the whole spawn RNG
    /// sequence.
    pub rng_seed: u32,
    /// Index into [`PreparedLevel::character_kinds`] naming the prop this body holds in its right
    /// hand (M4 phase B) -- `crate::logic::hold::held_item`'s `skin_logical`, resolved through the
    /// SAME `resolve_character_kind` path (and therefore the same dedup) a body skin takes, which
    /// is why it indexes the same list and needs the same offsetting in
    /// [`PreparedLevel::with_characters`]/[`PreparedLevel::merge`].
    ///
    /// `None` for empty hands, for a `hands` cell nothing resolves, and for every `tech.txt` body.
    /// That last one is a DECISION of `crate::level::scene::resolve_vehicle_body`, not a property
    /// of the data: a `PlacedCharacter` carries all seven equipment slots whatever section placed
    /// it, so a spawn row can arm a vehicle even though `tech.txt` has no `hold_type`/`hold_model`
    /// columns to draw one from. No shipped row does (measured: 0 of 194 tech bodies across the 31
    /// shipped tables carry anything in any slot), and one that did is now diagnosed rather than
    /// silently ignored (`scene::ignored_vehicle_item_slots`).
    pub held_kind: Option<usize>,
}

/// One [`CharacterKind`] piece's material, before texture dedup -- the caller-supplied input
/// [`PreparedLevel::with_characters`] folds into the shared texture pool. Mirrors the
/// `(texture_key, DecodedTexture, ..)` shape [`PreparedLevel::from_pieces`] already accepts for
/// level geometry.
pub struct CharacterKindMaterialInput {
    /// Raw (not yet normalized) logical texture path, as read off `Shaders.sys/units.shader`.
    pub texture_key: String,
    pub texture: DecodedTexture,
    pub blend: BlendMode,
    pub alpha_test: Option<f32>,
}

/// One [`CharacterKind`] before texture dedup -- see [`PreparedLevel::with_characters`].
pub struct CharacterKindInput {
    pub mesh: Arc<SkinMesh>,
    /// Parallel to `mesh.pieces()`.
    pub materials: Vec<CharacterKindMaterialInput>,
}
