//! Живой GPU-уровень `GpuLevel`: поля, статистика и переопределения (всё, кроме `create` и `render`).

use super::*;

/// Device-owned resources for one immutable [`PreparedLevel`].
pub struct GpuLevel {
    /// The caller's real surface format, tracked only to know when the present/blit pipeline
    /// (design doc's blending-space decision) needs rebuilding. The main per-material/per-stage
    /// pipelines target the constant [`LEVEL_COLOR_FORMAT`] and never depend on this.
    pub(super) format: wgpu::TextureFormat,
    pub(super) depth_size: (u32, u32),
    pub(super) depth: Depth,
    /// The level's own intermediate render target, always [`LEVEL_COLOR_FORMAT`] regardless of
    /// `format`. Resized alongside `depth`.
    pub(super) color: ColorTarget,
    pub(super) color_sampler: wgpu::Sampler,
    /// Keyed by per-stage render state (Task B5/M2.5 §2). Built once at `create()` time and never
    /// rebuilt afterward: every key's target format ([`LEVEL_COLOR_FORMAT`]) and depth format
    /// (`Depth32Float`) are both constants, independent of the caller's surface format. The
    /// compiled shader modules and pipeline layout that produced these pipelines are therefore not
    /// kept around as fields -- each `wgpu::RenderPipeline` retains what it needs internally.
    pub(super) pipelines: HashMap<PipelineKey, wgpu::RenderPipeline>,
    /// Whether the level has a lightmap atlas; recreating on a format change must preserve it.
    pub(super) lightmapped: bool,
    pub(super) _lightmap: Option<wgpu::Texture>,
    pub(super) camera_buffer: wgpu::Buffer,
    pub(super) camera_bind_group: wgpu::BindGroup,
    pub(super) draws: Vec<GpuDraw>,
    pub(super) textures: Vec<GpuTexture>,
    /// The lowest [`Floor::Numbered`] value present in the level, if any. This is what
    /// [`FloorVisibility::GroundOnly`] keeps: precomputed once here rather than every frame,
    /// because the draw set (and therefore the floor tags) never changes for a live [`GpuLevel`].
    pub(super) ground_floor: Option<u32>,
    /// The final full-screen resolve from [`Self::color`] into the caller's real `frame.color`
    /// (design doc's blending-space decision). Rebuilt only when `format` changes.
    pub(super) blit_shader: wgpu::ShaderModule,
    pub(super) blit_bind_group_layout: wgpu::BindGroupLayout,
    pub(super) blit_pipeline_layout: wgpu::PipelineLayout,
    pub(super) blit_pipeline: wgpu::RenderPipeline,
    pub(super) blit_uniform: wgpu::Buffer,
    pub(super) blit_bind_group: wgpu::BindGroup,
    pub(super) stats: GpuStats,
    pub(super) prepared_draws: Arc<[PreparedDraw]>,
    pub(super) prepared_textures: Arc<[DecodedTexture]>,
    pub(super) prepared_texture_keys: Arc<[String]>,
    pub(super) prepared_bounds: Obb3,
    /// Read once from the environment at `create()` (a diagnostic, so it never changes mid-level).
    pub(super) debug_lightmap: LightmapDebug,
    /// The level's halo sprites, rebuilt every frame and drawn after everything else. `None` when
    /// the level places no halo (10 of the 32 shipped maps).
    pub(super) halo_pass: Option<HaloPass>,
    /// Identity check for [`PreparedLevel::halos`], alongside the other prepared-snapshot guards.
    pub(super) prepared_halos: Arc<[HaloInstance]>,
    /// The level's particle systems. Unlike every other pass this one owns MUTABLE state -- its own
    /// clone of the prepared level's systems, advanced once per frame -- because
    /// [`PreparedLevel`] is an immutable snapshot that several `GpuLevel`s may share.
    /// `None` when the level places no particles (most of the 32 shipped maps).
    pub(super) particle_pass: Option<ParticlePass>,
    /// Identity check for [`PreparedLevel::particles`], as for halos above.
    pub(super) prepared_particles: Arc<[PlacedParticles]>,
    /// Блок D: проход СОБЫТИЙНЫХ эффектов — своих систем не имеет, рисует только то, что
    /// [`Self::set_event_effect_sprites`] положил на этот кадр. `None`, когда у уровня не
    /// разрешилось ни одного материала таблицы эффектов.
    pub(super) event_particle_pass: Option<ParticlePass>,
    /// Имя материала (колонка 4 `3DEffects.txt`) → индекс его группы в [`Self::event_particle_pass`].
    pub(super) event_material_index: BTreeMap<String, usize>,
    /// The level's whole population. Like [`Self::particle_pass`] this owns mutable
    /// per-frame state (every body's sampled/blended pose and deformed mesh), advanced once per
    /// frame from the same `clock_seconds` as everything else. `None` when
    /// [`PreparedLevel::characters`] is empty.
    pub(super) character_pass: Option<SkinPass>,
    /// Identity check for [`PreparedLevel::character_kinds`], as for halos/particles above.
    pub(super) prepared_character_kinds: Arc<[CharacterKind]>,
    /// Identity check for [`PreparedLevel::characters`], as for halos/particles above.
    pub(super) prepared_characters: Arc<[PlacedCharacterInstance]>,
    /// The level's population's shadows (`level/shadow_pass.rs`), drawn after every character and
    /// before halos (that module's own doc). `None` when the level places no characters, or its
    /// shadow material did not resolve -- the population then simply renders with no shadows.
    pub(super) shadow_pass: Option<ShadowPass>,
    /// Identity check for [`PreparedLevel::shadow_material`], as for halos/particles/characters
    /// above -- `Arc::ptr_eq` when both sides carry one, otherwise a plain `is_none()` match.
    pub(super) prepared_shadow_material: Option<Arc<ShadowMaterial>>,
    /// The tactical hex overlay (`level/grid_pass.rs`). `None` when
    /// [`PreparedLevel::grid_materials`] resolved no layer at all. Unlike halos/particles/the
    /// population, this pass carries no PLACEMENT data from [`PreparedLevel`] -- its per-frame hex
    /// lists are pushed from OUTSIDE `render` (in practice by `crate::level::scene::GameScene`, via
    /// [`Self::set_grid_overlay`]) since which hexes are highlighted is live gameplay state no
    /// [`PreparedLevel`] snapshot could see.
    pub(super) grid_pass: Option<GridPass>,
    /// Identity check for [`PreparedLevel::grid_materials`], as for halos/particles/characters
    /// above -- by `Arc::ptr_eq`.
    pub(super) prepared_grid_materials: Arc<GridMaterials>,
    /// The overlay content [`Self::set_grid_overlay`] most recently received but [`Self::render`]
    /// has not yet uploaded -- consumed (and cleared) at the START of the next `render` call, the
    /// same "caller sets, `render` uploads using `frame.device`/`frame.queue`" contract
    /// [`SkinPass::update`]/[`ShadowPass::update`] already follow for the population/shadows. This
    /// is what lets [`Self::set_grid_overlay`] take only `layers` -- no `device`/`queue` -- while
    /// still uploading through the real GPU handles `render`'s own [`skin_ui::scene::GpuFrame`]
    /// carries.
    pub(super) pending_grid_overlay: Option<GridOverlayLayers>,
    /// Содержимое [`Self::set_visibility_contours`], ожидающее следующего
    /// [`Self::render`] — тот же контракт «вызывающий кладёт, `render` заливает», что у
    /// [`Self::pending_grid_overlay`] выше. Отдельный канал, потому что конусы меняются
    /// независимо от слоёв гексов (у тех свой кэш-ключ в сцене).
    pub(super) pending_visibility_contours: Option<Vec<ContourStroke>>,
    /// The screen-space interface overlay -- widget pictures AND text, in one pass so their
    /// z-order is the widget tree's. Built on the first [`Self::render`], since it needs nothing
    /// but the frame's colour format. Kept beside the level's passes rather than inside
    /// [`PreparedLevel`] because interface art is not level data -- `SurfaceMgr`/`FontMgr` are
    /// process-wide singletons in the original (`dword_70EAA8`/`dword_70E848`) and the same files
    /// serve every map.
    pub(super) ui_pass: Option<crate::level::ui_pass::UiPass>,
    /// What [`Self::set_ui`] queued for the next [`Self::render`] -- same "caller sets, `render`
    /// uploads" contract as [`Self::pending_grid_overlay`].
    pub(super) pending_ui: crate::level::ui::UiFrame,
    /// M8 block 9: what [`Self::set_curtain`] queued -- the `Clear` of `sub_474CC0`.
    pub(super) pending_curtain: bool,
    /// b: `(character index, position, facing_degrees)` triples [`Self::set_character_transform_override`]
    /// queued but [`Self::render`] has not yet applied -- same "caller sets, `render` applies using
    /// the real GPU handles it already has in scope" contract as [`Self::pending_grid_overlay`].
    /// Several entries for the SAME index before the next `render` all apply, in order (harmless:
    /// only the last one for a given index has any visible effect) -- in practice
    /// `crate::level::scene::GameScene` only ever queues one entry per frame (at most one body
    /// walks at a time, that scene's own `ActiveMovement` doc).
    pub(super) pending_character_overrides: Vec<(usize, Vec3, f32)>,
    /// `(индекс дроу, матрица)` пары [`Self::set_draw_model_override`],
    /// поставленные в очередь до следующего [`Self::render`] — тот же контракт «вызывающий
    /// кладёт, `render` заливает», что у [`Self::pending_character_overrides`].
    pub(super) pending_draw_model_overrides: Vec<(usize, [f32; 16])>,
    /// Приживлённые оверрайды матриц дроу (из [`Self::pending_draw_model_overrides`],
    /// слитых на входе [`Self::render`]). Живут до пересоздания [`GpuLevel`]; сцена пушит
    /// анимируемые детали КАЖДЫЙ кадр, так что после пересборки карта восстанавливается
    /// сама, как и персонажные пуши.
    pub(super) draw_model_overrides: BTreeMap<usize, [f32; 16]>,
    /// `set_scattered_items` положил, [`Self::render`] зальёт в [`SkinPass`] — тот
    /// же контракт «вызывающий кладёт, `render` заливает», что у дверей и подсветки. Виды
    /// едут `Arc`'ами (клонирование дёшево, ресурсы строит только [`SkinPass`]), список —
    /// КАЖДЫЙ кадр: содержимое `[GameScene::world_drops]` — живое состояние игры, слепок
    /// загрузки его не видит.
    pub(super) pending_scattered_items:
        Option<(Vec<Arc<ScatteredItemKind>>, Vec<ScatteredItemDraw>)>,
    /// c: `(character index, action)` pairs [`Self::set_character_action_override`] queued but
    /// [`Self::render`] has not yet applied -- same "caller sets, `render` applies" contract as
    /// [`Self::pending_character_overrides`]. Unlike a transform override (which stays applied
    /// forever once pushed, `SkinPass::set_transform`'s own doc), an action override that is never
    /// followed by another one does NOT keep re-asserting itself: `SkinPass::set_character_action`
    /// is a single "switch now" request, not a per-frame pin, so `crate::level::scene::GameScene`
    /// must push a fresh entry every frame a body is meant to stay in `Action::Walk`/`Action::Turn`
    /// (in practice: only once per actual switch, since a repeated same-action request is a no-op,
    /// `idle::should_restart`'s own doc) and exactly once more, to `Action::Stay`, the instant it
    /// stops -- see `crate::level::scene::GameScene::active_movement_action`/
    /// `take_stopped_movement_action`'s own docs for how that scene drives this.
    pub(super) pending_character_action_overrides: Vec<(usize, Action)>,
    /// Те же заказы смены действия, но С ВЫБРАННЫМ на стороне логики вариантом клипа —
    /// сущности `+0x160` оригинала. Смерть — единственный живой писатель (пуш из
    /// [`crate::level::scene::GameScene::lay_corpse`]); тот же номер доезжает и до пересборки, так
    /// что труп играет один и тот же клип смерти через любое число пересборок.
    pub(super) pending_character_action_clip_overrides: Vec<(usize, Action, Option<usize>)>,
    /// `R4d`: `(номер рисуемого тела, строка, с какого показания часов, вариант клипа)` —
    /// [`Self::restore_character_action_override`] в очереди. Применяется в [`Self::render`] ПЕРЕД
    /// [`Self::pending_character_action_overrides`], потому что это восстановление ПРОШЛОГО
    /// состояния, а заказ того же кадра обязан лечь поверх него. Вариант (`None` у живых тел,
    /// `Some` у трупа).
    pub(super) pending_character_action_restores: Vec<(usize, Action, f32, Option<usize>)>,
    /// `(character index, that stance's clip pools)` pairs
    /// [`Self::set_character_stance_pools_override`] queued but [`Self::render`] has not yet
    /// applied — same "caller sets, `render` applies" contract as
    /// [`Self::pending_character_action_overrides`]. Like an action override and unlike a transform
    /// override, this is a single "switch now" request rather than a per-frame pin: the pools stay
    /// swapped on the instance until something swaps them again, so
    /// `crate::level::scene::GameScene` pushes exactly one entry per actual stance change, not one
    /// per frame.
    pub(super) pending_character_stance_pools: Vec<(usize, StancePools)>,
    /// 2026-08-14 (round 3): `(character index, the kind to hold)` pairs
    /// [`Self::set_character_held_kind_override`] queued but [`Self::render`] has not yet applied —
    /// same "caller sets, `render` applies" contract as [`Self::pending_character_stance_pools`],
    /// and the same "one entry per actual change, not one per frame" shape (the scene diffs against
    /// what it last pushed; `SkinPass::set_held_kind` refuses a no-op on its own side too).
    pub(super) pending_character_held_kinds: Vec<(usize, Option<usize>)>,
    /// Тело, которое НЕ рисуется, потому что из его глаз сейчас смотрят — ≙ `sub_445B70`,
    /// чьё тело целиком: «режим камеры `2` И модель равна `dword_70E844`». Проверка стоит в шаге
    /// отрисовки модели `sub_443EA0` и снимает вместе с телом и предмет в его руке.
    ///
    /// ⛔ Индекс здесь — **РИСУЕМОГО** тела, как и у всех соседних пушей. До 2026-08-20 сюда шёл
    /// `Camera::attached_body`, то есть индекс РАЗМЕЩЕНИЯ, и на карте, где рисуются не все тела
    /// (`china_town`: `71` против `68`), пропадал кто-то посторонний, а тот, из чьих глаз смотрят,
    /// оставался на экране — владелец видел изнутри собственную голову. Реестр `REGLAMENT` §6,
    /// дефект того же класса, что и «пуш ушёл по индексу `70`, которого в списке рисуемых нет».
    pub(super) hidden_character: Option<usize>,
    /// п.32 аудита (туман войны): РИСУЕМЫЕ тела, которых сторона игрока ещё ни разу не видела
    /// на этой карте, — их кадр не рисует ни в проходе тел, ни в тенях. Ставит сцена КАЖДЫЙ кадр
    /// ([`Self::set_unseen_characters`]), как и все «содержимое кадра»-пуши; список читается в
    /// [`Self::render`] на месте, отдельного pending-а ему не нужно — сравнивать не с чем, состав
    /// множества меняется только событиями видимости.
    pub(super) unseen_characters: std::collections::HashSet<usize>,
}

/// Whether two [`PreparedLevel::shadow_material`] snapshots are the SAME one, by identity
/// (`Arc::ptr_eq`) rather than by value -- matching every other prepared-snapshot guard in
/// [`GpuLevel::render`], which exists to catch a caller swapping in a whole different
/// [`PreparedLevel`] without recreating the [`GpuLevel`], not to detect two structurally-equal but
/// separately-allocated materials.
pub(super) fn same_shadow_material(
    a: Option<&Arc<ShadowMaterial>>,
    b: Option<&Arc<ShadowMaterial>>,
) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    }
}

/// One [`GridPassSetup`] slot from a resolved [`GridLayerMaterial`], or `None` when that layer's
/// material never resolved -- a plain function rather than a closure so its output can genuinely
/// borrow `material`'s own lifetime (a closure's inferred return type cannot express that).
pub(super) fn grid_layer_setup<'a>(
    material: &'a Option<GridLayerMaterial>,
    name: &'a str,
) -> Option<GridLayerSetup<'a>> {
    material.as_ref().map(|material| GridLayerSetup {
        name,
        texture: &material.texture,
        blend: blend_state(pipeline_blend(material.blend)),
        // Every shipped layer's UV scale is `super::grid_pass::UV_SCALE` (`1.0`) -- the original's
        // own per-layer struct carries this as a field, not a shared constant, so this port
        // threads it the same way rather than hardcoding it inside `GridLayer`.
        uv_scale: crate::level::grid_pass::UV_SCALE,
    })
}

impl GpuLevel {
    /// `clock_seconds` is the port's own level clock (recon `ANIMATION-AND-COLOR.md`'s
    /// `dword_70D960`): a monotonically increasing seconds value, threaded in explicitly by the
    /// caller rather than read from a hidden global default -- this is what lets a capture/test
    /// pin animation to an exact, reproducible value (`level_capture.rs`'s two-pinned-clock
    /// captures) while `GameScene` advances its own copy once per real frame in `tick`.
    ///
    /// `gamma` is `system.video.gamma`, already clamped to `[GAMMA_MIN, GAMMA_MAX]`
    /// (`VideoConfig::gamma`) -- the present/blit pass's whole-frame tone-curve exponent (recon
    /// `LIGHTING-AND-GAMMA.md` Q2, see `present_blit.wgsl`'s file-level comment for the formula).
    /// Halos that contributed to the last rendered frame, and how many triangles their occlusion
    /// test traces against. `None` when the level has no halos.
    #[must_use]
    pub fn halo_stats(&self) -> Option<(usize, usize)> {
        self.halo_pass
            .as_ref()
            .map(|halos| (halos.visible_count(), halos.occluder_triangles()))
    }

    /// Particle systems the level placed and the sprites they produced for the last rendered frame.
    /// `None` when the level has no particles.
    #[must_use]
    pub fn particle_stats(&self) -> Option<(usize, usize)> {
        self.particle_pass
            .as_ref()
            .map(|particles| (particles.len(), particles.drawn_sprites()))
    }

    /// Блок D: сколько спрайтов СОБЫТИЙНЫХ эффектов попало в последний нарисованный кадр.
    ///
    /// Это и есть число, которым проверяется, что выстрел или взрыв дошли до экрана: гейт на
    /// логике менеджера зелен и тогда, когда рендер её не читает. `None` — у уровня нет прохода
    /// событийных эффектов вовсе.
    #[must_use]
    pub fn event_effect_stats(&self) -> Option<usize> {
        self.event_particle_pass
            .as_ref()
            .map(ParticlePass::event_sprites)
    }

    /// Блок D: спрайты событийных эффектов на СЛЕДУЮЩИЙ кадр, по имени материала
    /// (`level::effects::EffectManager::sprites_by_material`).
    ///
    /// Тот же контракт «вызывающий кладёт, `render` заливает», что у [`Self::set_grid_overlay`]:
    /// GPU здесь не трогается (нет ни `device`, ни `queue`). Материал, которого в таблице
    /// эффектов уровня нет, молча пропускается — ровно как оригинал молча выходит на ненайденный
    /// ключ системы.
    pub fn set_event_effect_sprites(&mut self, groups: Vec<(String, Vec<ParticleSprite>)>) {
        let Some(pass) = self.event_particle_pass.as_mut() else {
            return;
        };
        let indexed = groups
            .into_iter()
            .filter_map(|(material, sprites)| {
                self.event_material_index
                    .get(&material)
                    .map(|index| (*index, sprites))
            })
            .collect();
        pass.set_event_sprites(indexed);
    }

    /// The level's population size and, summed across every body's every piece, the total vertex
    /// count and total index count, for load-summary/test reporting the same way
    /// [`Self::halo_stats`]/[`Self::particle_stats`] report their own passes. `None` when the
    /// level placed nobody. See [`SkinPass::stats`]'s own doc for why the index count is reported
    /// separately from the vertex count.
    #[must_use]
    pub fn character_stats(&self) -> Option<(usize, usize, usize)> {
        self.character_pass.as_ref().map(SkinPass::stats)
    }

    /// A3: hands the population pass the live `game.anispeed`
    /// ([`SkinPass::set_anispeed`]'s own doc for the value's shape and its guard).
    ///
    /// The caller is `crate::level::scene::GameScene`, right after it creates this `GpuLevel`: the
    /// scene is the half that reads `system.cfg`, and this pass is the half that has to scale clip
    /// time by it, or a body's legs would run at one speed while its travel used another (the
    /// scene measures root-motion speeds with the SAME value — `movement::walking_speed`).
    ///
    /// A level that placed nobody has no pass, and then this is a no-op.
    pub fn set_anispeed(&mut self, anispeed: f32) {
        if let Some(pass) = self.character_pass.as_mut() {
            pass.set_anispeed(anispeed);
        }
    }

    /// M8 (A): where body `index`'s named bone sits in the world after the last
    /// [`SkinPass::update`] — see [`SkinPass::character_bone_world`] for the exact matrix and for
    /// every reason it can answer `None`.
    ///
    /// This is the ONE thing the view-from-a-soldier camera needs out of the GPU side, and it is a
    /// pure read of state the population update already computed for its own vertices.
    #[must_use]
    pub fn character_bone_world(&self, index: usize, bone: &str) -> Option<glam::Mat4> {
        self.character_pass
            .as_ref()?
            .character_bone_world(index, bone)
    }

    /// Где НАРИСОВАННОЕ тело `index` стоит прямо сейчас — [`SkinPass::character_position`].
    ///
    /// Существует для проверки того, что расхождение «логическое место против нарисованного» не
    /// вернётся: пересборка уровня строит инстансы из слепка загрузки, и сцена обязана заново
    /// сообщить рендеру живые места (`crate::level::scene::GameScene::all_body_transforms`).
    #[must_use]
    pub fn character_position(&self, index: usize) -> Option<glam::Vec3> {
        self.character_pass.as_ref()?.character_position(index)
    }

    /// How many characters have a drawn shadow (always the whole population -- `ShadowPass` does
    /// not fade or cull any of them, unlike halos). `None` when the level has no shadow pass at
    /// all (no population, or the shadow material did not resolve).
    #[must_use]
    pub fn shadow_stats(&self) -> Option<usize> {
        self.shadow_pass.as_ref().map(ShadowPass::len)
    }

    /// What [`Self::render`] should draw over the finished frame on its NEXT call. Replaces
    /// the previous frame wholesale, the way [`Self::set_grid_overlay`] does -- the caller owns the
    /// whole overlay, not a diff of it.
    ///
    /// Takes no `device`/`queue`: the pictures and glyph atlases it names are uploaded inside
    /// [`Self::render`], where the real GPU handles are already in scope, and cached by key from
    /// then on. Same "caller sets, `render` uploads" contract every other mutable pass in this
    /// renderer follows.
    pub fn set_ui(&mut self, frame: crate::level::ui::UiFrame) {
        self.pending_ui = frame;
    }

    /// M8 block 9 ≙ the `Clear` that opens `HiddenMovementScreen`'s render slot (`sub_474CC0`,
    /// `0x474CC0`): with the curtain up the finished world is thrown away and the frame is black
    /// before the interface overlay is drawn over it.
    ///
    /// Same "caller sets, [`Self::render`] applies" contract as [`Self::set_ui`], and pushed from
    /// the same place — see `GameScene::render`.
    pub fn set_curtain(&mut self, curtain: bool) {
        self.pending_curtain = curtain;
    }

    /// Whether the last [`Self::set_curtain`] asked for a blacked-out frame. Diagnostic, for a test
    /// that wants to name the state without reading pixels.
    #[must_use]
    pub fn curtain(&self) -> bool {
        self.pending_curtain
    }

    /// How many glyph quads the last [`Self::render`] drew. Diagnostic for a test that wants to
    /// know text really reached the GPU rather than being dropped by a missing font.
    #[must_use]
    pub fn text_glyphs_drawn(&self) -> usize {
        self.ui_pass
            .as_ref()
            .map_or(0, crate::level::ui_pass::UiPass::glyphs_drawn)
    }

    /// How many PICTURE quads it drew -- the widget half of the same counter.
    #[must_use]
    pub fn ui_pictures_drawn(&self) -> usize {
        self.ui_pass
            .as_ref()
            .map_or(0, crate::level::ui_pass::UiPass::pictures_drawn)
    }

    /// Both together.
    #[must_use]
    pub fn ui_quads_drawn(&self) -> usize {
        self.ui_pass
            .as_ref()
            .map_or(0, crate::level::ui_pass::UiPass::quads_drawn)
    }

    /// How many distinct interface textures the overlay's cache holds.
    #[must_use]
    pub fn ui_textures_cached(&self) -> usize {
        self.ui_pass
            .as_ref()
            .map_or(0, crate::level::ui_pass::UiPass::textures_cached)
    }

    /// Records `layers` as the tactical hex overlay content [`Self::render`] should upload
    /// and draw on its NEXT call -- it does not touch the GPU itself (no `device`/`queue`
    /// parameter at all), matching the "caller sets, `render` uploads" contract every other mutable
    /// pass in this renderer already follows (`SkinPass::update`/`ShadowPass::update`, both called
    /// from inside `render` where `frame.device`/`frame.queue` are already in scope). A caller that
    /// calls this several times before the next `render` only pays for the LAST one: each call
    /// simply overwrites [`Self::pending_grid_overlay`].
    ///
    /// Deliberately NOT part of [`Self::render`]'s own signature: which hexes are highlighted is
    /// live gameplay/UI state (`crate::level::scene::GameScene`'s squad/grid/toggle), not anything
    /// [`PreparedLevel`] -- an immutable, possibly-shared level snapshot -- could carry, and adding
    /// a parameter to `render` would have forced every existing caller (the corpus capture tests,
    /// `examples/shoot.rs`) to thread one through even though none of them care about this overlay.
    pub fn set_grid_overlay(&mut self, layers: GridOverlayLayers) {
        self.pending_grid_overlay = Some(layers);
    }

    /// Записывает штрихи белых контуров зон видимости (`sub_443FA0`,
    /// материал `purewhite`), которые следующий [`Self::render`] зальёт в пятый слот пасса
    /// тактических меток — см. [`Self::set_grid_overlay`]'s «caller sets, `render` uploads»
    /// контракт. Пустой список (конусы выключены) — легальная константа: слот просто
    /// перестаёт рисоваться, [`GridPass::update_contours`]'s content-equality skip делает
    /// повторную заливку того же «пусто» бесплатной.
    pub fn set_visibility_contours(&mut self, strokes: Vec<ContourStroke>) {
        self.pending_visibility_contours = Some(strokes);
    }

    /// b: queues a body's OWN world position/facing to override whatever
    /// [`PreparedLevel::characters`]'s load-time `position`/`facing_degrees` it was drawn with --
    /// [`Self::render`]'s NEXT call applies it (via `SkinPass::set_transform`) before that pass's
    /// own `update`, same "caller sets, `render` applies" contract as [`Self::set_grid_overlay`].
    ///
    /// ⛔ `index` индексирует [`PreparedLevel::characters`] — и это **НЕ** индекс
    /// `crate::level::scene::PopulationPlacement`, что бы ни утверждал этот же комментарий до
    /// 2026-08-16. Тела, которые не рисуются (торговцы, несобравшиеся скины), в `characters` не
    /// попадают вовсе, и с первого же пропуска нумерации расходятся: на `china_town` их `71`
    /// против `68`. Переводчик один — `crate::level::scene::GameScene::drawn_body`; звать этот
    /// метод, минуя его, значит двигать чужую модель или не двигать ничего.
    ///
    /// **This alone does NOT change which clip the body is playing** -- only the rigid position/
    /// rotation ([`SkinPass::set_transform`]'s own doc). M5.5b shipped this method with no sibling
    /// at all (a walking body's legs never animated a walk cycle, `oracle/KNOWN_DIVERGENCES.md`'s
    /// M5.5b entry); M5.5c added [`Self::set_character_action_override`] as the paired call a real
    /// walker (`crate::level::scene::GameScene`) now ALSO makes every frame it pushes this one, so
    /// the two together move a walking body AND animate it -- but this method by itself still only
    /// ever touches placement, exactly as before.
    pub fn set_character_transform_override(
        &mut self,
        index: usize,
        position: [f32; 3],
        facing_degrees: f32,
    ) {
        self.pending_character_overrides
            .push((index, Vec3::from_array(position), facing_degrees));
    }

    /// Ставит в очередь матрицу модели для дроу `draw_index` — визуальная
    /// половина анимации детали уровня (створка двери). Матрица — в представлении
    /// `PreparedDraw::model` (engine `Matrix3`, прогнанный через
    /// [`super::camera::engine_matrix3_to_glam`]). [`Self::render`]'s NEXT call applies it
    /// to EVERY stage of that draw, same "caller sets, `render` applies" contract as
    /// [`Self::set_character_transform_override`]; the override survives until another call
    /// for the same index — the scene pushes animated parts EVERY frame, so a level rebuild
    /// (which drops this [`GpuLevel`]) re-arms itself on the next frame.
    ///
    /// `draw_index` индексирует `prepared.draws` ровно так, как их пронумеровала сборка
    /// уровня (legacy-пакеты, затем multipass, затем смежные `merge`-приложения); переводчик
    /// один — `crate::level::scene`'s статическая сборка, зовущий минуя её значит двигать
    /// чужой кусок геометрии.
    pub fn set_draw_model_override(&mut self, draw_index: usize, model: [f32; 16]) {
        self.pending_draw_model_overrides.push((draw_index, model));
    }

    /// Модели лежащих предметов ЭТОГО кадра — тот же контракт «вызывающий кладёт,
    /// [`Self::render`] заливает», что у дверей и подсветки. Сцена зовёт КАЖДЫЙ кадр (содержимое
    /// `[GameScene::world_drops]` — живое состояние), поэтому пересборка уровня ничего не теряет.
    ///
    /// `kinds` — виды, на которые ссылаются `items` (по [`ScatteredItemDraw::kind`]); повторная
    /// посылка уже известного вида (`Arc::ptr_eq`) бесплатна, GPU-ресурсы строит только
    /// [`SkinPass`], при первом появлении вида в кадре — как у оригинала: скин предмета грузится
    /// при создании `ScatteredItem` (`[ДИЗ 0x40F350]`).
    pub fn set_scattered_items(
        &mut self,
        kinds: Vec<Arc<ScatteredItemKind>>,
        items: Vec<ScatteredItemDraw>,
    ) {
        self.pending_scattered_items = Some((kinds, items));
    }

    /// Диагностический шов: сколько моделей лежащих предметов и сколько их видов
    /// вошло в ПОСЛЕДНИЙ нарисованный кадр. `None` — кадр ещё не рисовался.
    #[must_use]
    pub fn scattered_item_stats(&self) -> Option<(usize, usize)> {
        self.character_pass
            .as_ref()
            .map(|characters| characters.scattered_item_stats())
    }

    /// Диагностический шов: какая матрица сейчас ОВЕРРАЙЖЕНА у дроу
    /// `draw_index` — то, что Applied в прошлом `render`'е, а не поставлено в очередь.
    #[must_use]
    pub fn draw_model_override(&self, draw_index: usize) -> Option<&[f32; 16]> {
        self.draw_model_overrides.get(&draw_index)
    }

    /// c: queues a request for body `index` to switch to `action` right now
    /// (`SkinPass::set_character_action`'s own doc -- `sub_448B40`'s externally-triggered switch).
    /// [`Self::render`]'s NEXT call applies it, same "caller sets, `render` applies" contract as
    /// [`Self::set_character_transform_override`] -- and, like that method, does not itself touch
    /// the GPU. `index` is the same index [`Self::set_character_transform_override`] uses.
    pub fn set_character_action_override(&mut self, index: usize, action: Action) {
        self.pending_character_action_overrides
            .push((index, action));
    }

    /// Заказ смены действия С ВЫБРАННЫМ вариантом клипа — `+0x160` оригинала
    /// (`[ДИЗ 0x44A107..0x44A10E]`), который порт держит на стороне логики. Живой писатель один —
    /// смерть (`crate::level::scene::GameScene::lay_corpse`): вариант клипа смерти выбирается
    /// один раз и обязан доезжать до рендера и в этот кадр, и при каждой пересборке. `None` в
    /// `clip` — играть нечего/вариант не выбран (пустая death-ячейка): заказ остаётся, инстанс
    /// сам отфолбэкает. Применение в [`Self::render`] — вместе с
    /// [`Self::set_character_action_override`], ПОСЛЕ восстановлений.
    pub fn set_character_action_clip_override(
        &mut self,
        index: usize,
        action: Action,
        clip: Option<usize>,
    ) {
        self.pending_character_action_clip_overrides
            .push((index, action, clip));
    }

    /// `R4d`: ставит в очередь ВОССТАНОВЛЕНИЕ движения тела `index` — «оно уже играет `action`,
    /// начатое на `since_clock`». Отличия от [`Self::set_character_action_override`] и почему их
    /// три — `SkinPass::restore_character_action`; кто зовёт —
    /// `crate::level::scene::GameScene::all_body_actions`, из ветки СБОРКИ уровня.
    ///
    /// `fixed_clip` — вариант клипа с той же стороны логики, что и строка; у живых тел
    /// `None` (вариант перебирает инстанс), у трупа — номер клипа смерти из дома показа.
    pub fn restore_character_action_override(
        &mut self,
        index: usize,
        action: Action,
        since_clock: f32,
        fixed_clip: Option<usize>,
    ) {
        self.pending_character_action_restores
            .push((index, action, since_clock, fixed_clip));
    }

    /// Какую строку матрицы клипов тело `index` играет прямо сейчас и с какого показания часов —
    /// диагностический шов `R4d`, пара к [`Self::character_stance_pools`] и с той же оговоркой про
    /// «видно применённое, а не поставленное в очередь».
    #[must_use]
    pub fn character_action(&self, index: usize) -> Option<(Action, f32)> {
        self.character_pass.as_ref()?.character_action(index)
    }

    /// Диагностический шов: какую пару (строка, клип внутри строки) тело `index` играет
    /// прямо сейчас — тот самый `+0x160` оригинала, снятый с рендера ПОСЛЕ применения пушей.
    #[must_use]
    pub fn character_clip(&self, index: usize) -> Option<(Action, usize)> {
        self.character_pass.as_ref()?.character_clip(index)
    }

    /// Queues a request for body `index` to switch to a different stance block's clip pools
    /// right now (`SkinPass::set_character_stance_pools`'s own doc — `sub_449800`, the whole
    /// animation side of the original's stance change). [`Self::render`]'s NEXT call applies it,
    /// same "caller sets, `render` applies" contract as
    /// [`Self::set_character_action_override`]; `index` is the same index that method uses.
    pub fn set_character_stance_pools_override(&mut self, index: usize, pools: StancePools) {
        self.pending_character_stance_pools.push((index, pools));
    }

    /// 2026-08-14 (round 3): queues the PROP body `index` holds in its right hand
    /// (`SkinPass::set_held_kind`'s own doc — `GraphHuman` slot 9 feeding the model of the ACTIVE
    /// item, not of slot `3`). [`Self::render`]'s NEXT call applies it, same "caller sets, `render`
    /// applies" contract as [`Self::set_character_stance_pools_override`]; `index` is the same index
    /// that method uses, and `kind` indexes [`PreparedLevel::character_kinds`] exactly as
    /// [`PlacedCharacterInstance::held_kind`] does.
    ///
    /// `None` empties the hand. Unlike the transform override this is a "switch now" request, not a
    /// per-frame pin: the prop stays until something swaps it again.
    pub fn set_character_held_kind_override(&mut self, index: usize, kind: Option<usize>) {
        self.pending_character_held_kinds.push((index, kind));
    }

    /// Тело, которое рендер не рисует, потому что из его глаз смотрят
    /// ([`Self::hidden_character`], `sub_445B70`). Индекс — РИСУЕМОГО тела; переводит
    /// `crate::level::scene::GameScene::drawn_body`, и делать это обязан вызывающий.
    pub fn set_hidden_character(&mut self, drawn: Option<usize>) {
        self.hidden_character = drawn;
    }

    /// Что сейчас скрыто ([`Self::set_hidden_character`]) — диагностический шов.
    #[must_use]
    pub fn hidden_character(&self) -> Option<usize> {
        self.hidden_character
    }

    /// п.32 аудита (туман войны): РИСУЕМЫЕ тела, которых кадр НЕ рисует — враги, ещё не
    /// замеченные стороной игрока на этой карте. Ставится КАЖДЫЙ кадр (состав — живое состояние
    /// видимости), применяется в [`Self::render`]: проход тел
    /// ([`SkinPass::draw_with_hidden`]) и тени ([`ShadowPass::set_unseen`]) читают одно и то же
    /// множество. «Чёрных клеток» тумана НЕТ — гейт только сущностей, как у оригинала.
    pub fn set_unseen_characters(&mut self, drawn: &[usize]) {
        self.unseen_characters = drawn.iter().copied().collect();
    }

    /// Что сейчас в тумане ([`Self::set_unseen_characters`]) — диагностический шов: приёмка
    /// тумана мерит множество, не пиксели.
    #[must_use]
    pub fn unseen_characters(&self) -> &std::collections::HashSet<usize> {
        &self.unseen_characters
    }

    /// Which kind body `index` is holding as a prop right now — `None` for an empty hand, and for
    /// a level with no character pass at all. Diagnostic/test seam, the role
    /// [`Self::grid_stats`] plays for the overlay; ⚠️ reads the state the LAST [`Self::render`]
    /// applied, so a queued-but-unapplied override is not visible here.
    #[must_use]
    pub fn character_held_kind(&self, index: usize) -> Option<usize> {
        self.character_pass.as_ref()?.held_kind(index)
    }

    /// Какую строку матрицы клипов тело `index` играет прямо сейчас — тот же диагностический шов,
    /// что [`Self::character_held_kind`], и с той же оговоркой: видно состояние, применённое
    /// ПОСЛЕДНИМ [`Self::render`], а не поставленное в очередь
    /// [`Self::set_character_stance_pools_override`].
    #[must_use]
    pub fn character_stance_pools(&self, index: usize) -> Option<StancePools> {
        self.character_pass.as_ref()?.character_stance_pools(index)
    }

    /// Hexes currently drawn per tactical overlay slot (`[path, front, joint, land]`,
    /// [`super::grid_pass::GridOverlayLayers::slots`]'s own order) -- `[0, 0, 0, 0]` when the level
    /// resolved no grid overlay material at all. Diagnostic and device-test seam, the role
    /// [`Self::shadow_stats`]-equivalent accessors play for every other pass in this renderer.
    #[must_use]
    pub fn grid_stats(&self) -> [usize; 4] {
        self.grid_pass.as_ref().map_or([0; 4], GridPass::stats)
    }

    /// Отрезки белого контура (`purewhite`), залитые последним
    /// [`Self::render`], — диагностический шов пятого слота, как [`Self::grid_stats`].
    #[must_use]
    pub fn contour_stats(&self) -> usize {
        self.grid_pass
            .as_ref()
            .map_or(0, GridPass::contour_segments)
    }

    #[must_use]
    pub const fn stats(&self) -> GpuStats {
        self.stats
    }
}
