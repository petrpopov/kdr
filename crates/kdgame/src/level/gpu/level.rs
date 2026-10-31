//! Живой GPU-уровень `GpuLevel`: поля, статистика и переопределения (всё, кроме `create` и `render`).

use super::*;

/// Нижняя граница масштаба 3D, процентов: меньше мир превращается в кашу (ключ порта ограничивает себя выше, это страховка от файла, вписанного рукой).
pub const RENDER_SCALE_MIN: u32 = 25;

/// Размер цели мира для кадра `frame` при масштабе `percent` (зажимается в [`RENDER_SCALE_MIN`]`..=100`): округление к ближайшему, не меньше пикселя. `100` — ровно размер кадра.
#[must_use]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn scaled_target_size(frame: (u32, u32), percent: u32) -> (u32, u32) {
    world_target_size(frame, None, percent)
}

/// Размер цели мира: кадр `frame`, по каждой стороне не больше выбранного разрешения `resolution` (полный экран без рамки, [`GpuLevel::set_world_resolution`]), затем масштаб 3D `percent` ([`scaled_target_size`]). Интерфейс рисуется в полном кадре, от обоих не зависит.
#[must_use]
pub fn world_target_size(
    frame: (u32, u32),
    resolution: Option<(u32, u32)>,
    percent: u32,
) -> (u32, u32) {
    let base = resolution.map_or(frame, |(w, h)| {
        (w.clamp(1, frame.0.max(1)), h.clamp(1, frame.1.max(1)))
    });
    let percent = u64::from(percent.clamp(RENDER_SCALE_MIN, 100));
    let scale = |side: u32| ((u64::from(side) * percent + 50) / 100).max(1) as u32;
    (scale(base.0), scale(base.1))
}

/// Ресурсы устройства для одного неизменяемого [`PreparedLevel`].
pub struct GpuLevel {
    /// Реальный формат поверхности вызывающего — чтобы знать, когда пересобрать present/blit-пайплайн; основные пайплайны целят в константный [`LEVEL_COLOR_FORMAT`].
    pub(super) format: wgpu::TextureFormat,
    /// Размер цели мира: `depth` и `color` ([`Self::set_render_scale`] и размер кадра).
    pub(super) depth_size: (u32, u32),
    /// Доля разрешения кадра, в которой рисуется мир, в процентах (`port.video.scale3d`): `100` — по размеру кадра. Интерфейс всегда в полном разрешении.
    pub(super) render_scale: u32,
    /// Выбранное игроком разрешение мира в полном экране без рамки (`port.window.width/height`); `None` — по кадру.
    pub(super) world_resolution: Option<(u32, u32)>,
    pub(super) depth: Depth,
    /// Промежуточная цель уровня, всегда [`LEVEL_COLOR_FORMAT`]; ресайзится вместе с `depth`.
    pub(super) color: ColorTarget,
    /// Сэмплеры уровня: показ, повтор/обрезка базовой текстуры, атлас. Держатся ради пересборки ([`Self::rebuild`]): новые bind group текстур берут те же сэмплеры.
    pub(super) samplers: LevelSamplers,
    /// Устройство, на котором собраны ресурсы: пересборка на другом устройстве ничего не переиспользует.
    pub(super) device_id: wgpu::Device,
    /// Раскладки bind group уровня — к ним привязаны конвейеры и bind group всех проходов; пересборка обязана строить новое на тех же.
    pub(super) layouts: Layouts,
    /// Вид атласа лайтмапов для bind group текстур, `None` у уровня без атласа.
    pub(super) lightmap_view: Option<wgpu::TextureView>,
    /// Проверка тождества [`PreparedLevel::lightmap`] для пересборки.
    pub(super) prepared_lightmap: Option<Arc<DecodedTexture>>,
    /// Что лежит в каждой ячейке [`Self::textures`] (параллельно): по ним пересборка оставляет на видеокарте неизменившиеся текстуры.
    pub(super) texture_slots: Vec<TextureSlot>,
    /// Проверки тождества материалов проходов ореолов и частиц для пересборки.
    pub(super) prepared_halo_material: Option<Arc<HaloMaterial>>,
    pub(super) prepared_particle_materials: Arc<[ParticleMaterial]>,
    pub(super) prepared_event_particle_materials: Arc<[ParticleMaterial]>,
    /// Собран ли этот уровень целиком ([`Self::create`]), а не пересобран из прежнего ([`Self::rebuild`]).
    pub(super) full_build: bool,
    /// Построено ли население заново при этой сборке: тогда тела стоят по слепку [`PreparedLevel::characters`], и сцене нужно заново сообщить им место, позу и предмет. При переиспользованном проходе тела сохранили своё состояние.
    pub(super) population_fresh: bool,
    /// Следующая пересборка обязана построить население заново, даже если слепок тел не изменился ([`Self::mark_population_stale`]).
    pub(super) population_stale: bool,
    /// Пайплайны по состоянию рендера стадии: строятся один раз в `create()` (форматы цели и глубины константны), модули шейдеров и layout не хранятся.
    pub(super) pipelines: HashMap<PipelineKey, Arc<wgpu::RenderPipeline>>,
    /// Есть ли у уровня атлас лайтмапов; пересоздание при смене формата должно его сохранить.
    pub(super) lightmapped: bool,
    pub(super) _lightmap: Option<wgpu::Texture>,
    pub(super) camera_buffer: wgpu::Buffer,
    pub(super) camera_bind_group: wgpu::BindGroup,
    pub(super) draws: Vec<GpuDraw>,
    /// Общие буферы uniform всех стадий `draws` ([`StageUniforms`]); переживают пересборку.
    pub(super) stage_uniforms: StageUniforms,
    pub(super) textures: Vec<GpuTexture>,
    /// Наименьший [`Floor::Numbered`] уровня; его оставляет [`FloorVisibility::GroundOnly`], считается один раз (набор draw и теги этажей не меняются).
    pub(super) ground_floor: Option<u32>,
    /// Финальный полноэкранный перенос [`Self::color`] в `frame.color` вызывающего; пересобирается только при смене `format`.
    pub(super) blit_shader: Arc<wgpu::ShaderModule>,
    pub(super) blit_bind_group_layout: Arc<wgpu::BindGroupLayout>,
    pub(super) blit_pipeline_layout: Arc<wgpu::PipelineLayout>,
    pub(super) blit_pipeline: Arc<wgpu::RenderPipeline>,
    pub(super) blit_uniform: wgpu::Buffer,
    pub(super) blit_bind_group: wgpu::BindGroup,
    pub(super) stats: GpuStats,
    pub(super) prepared_draws: Arc<[PreparedDraw]>,
    pub(super) prepared_textures: Arc<[Arc<DecodedTexture>]>,
    pub(super) prepared_texture_keys: Arc<[String]>,
    pub(super) prepared_bounds: Obb3,
    /// Читается из окружения один раз в `create()` (диагностика).
    pub(super) debug_lightmap: LightmapDebug,
    /// Ореолы уровня: пересобираются каждый кадр, рисуются после всего; `None`, если ореолов нет (10 из 32 карт).
    pub(super) halo_pass: Option<HaloPass>,
    /// Проверка тождества [`PreparedLevel::halos`], как прочие защиты снимка.
    pub(super) prepared_halos: Arc<[HaloInstance]>,
    /// Системы частиц уровня. Единственный проход с ИЗМЕНЯЕМЫМ состоянием — свой клон систем снимка, шагающий раз в кадр ([`PreparedLevel`] — неизменяемый общий снимок). `None`, если частиц нет.
    pub(super) particle_pass: Option<ParticlePass>,
    /// Проверка тождества [`PreparedLevel::particles`].
    pub(super) prepared_particles: Arc<[PlacedParticles]>,
    /// Проход СОБЫТИЙНЫХ эффектов: своих систем нет, рисует то, что положил [`Self::set_event_effect_sprites`]; `None`, если не разрешился ни один материал таблицы эффектов.
    pub(super) event_particle_pass: Option<ParticlePass>,
    /// Имя материала (колонка 4 `3DEffects.txt`) → индекс группы в [`Self::event_particle_pass`].
    pub(super) event_material_index: BTreeMap<String, usize>,
    /// YOLO «современные взрывы» ([`super::modern_fx`]): строится при первом кадре с галкой `port.yolo.modern_explosions`, до того `None`.
    pub(super) modern_fx: Option<super::modern_fx::ModernFx>,
    /// Спрайты событийных эффектов, отложенные до `render` при включённой галке: делить их между обычным и YOLO-проходом можно только там, где есть устройство (проход строится лениво).
    pub(super) modern_fx_pending: Option<Vec<(String, Vec<ParticleSprite>)>>,
    /// Всё население уровня: изменяемое покадровое состояние (поза и деформированный меш каждого тела), шагает раз в кадр от общих `clock_seconds`; `None`, если [`PreparedLevel::characters`] пуст.
    pub(super) character_pass: Option<SkinPass>,
    /// Проверка тождества [`PreparedLevel::character_kinds`].
    pub(super) prepared_character_kinds: Arc<[CharacterKind]>,
    /// Проверка тождества [`PreparedLevel::characters`].
    pub(super) prepared_characters: Arc<[PlacedCharacterInstance]>,
    /// Тени населения (`level/shadow_pass.rs`): после всех персонажей и до ореолов; `None` без персонажей или без разрешённого материала тени.
    pub(super) shadow_pass: Option<ShadowPass>,
    /// Проверка тождества [`PreparedLevel::shadow_material`]: `Arc::ptr_eq`, иначе совпадение `is_none()`.
    pub(super) prepared_shadow_material: Option<Arc<ShadowMaterial>>,
    /// Тактическая гекс-накладка (`level/grid_pass.rs`); `None`, если [`PreparedLevel::grid_materials`] не разрешил ни одного слоя. Списки гексов приходят снаружи ([`Self::set_grid_overlay`], на деле `crate::level::scene::GameScene`): это живое состояние игры, снимку недоступное.
    pub(super) grid_pass: Option<GridPass>,
    /// Проверка тождества [`PreparedLevel::grid_materials`] (`Arc::ptr_eq`).
    pub(super) prepared_grid_materials: Arc<GridMaterials>,
    /// Содержимое [`Self::set_grid_overlay`], которое [`Self::render`] ещё не залил: расходуется в НАЧАЛЕ следующего `render` (вызывающий кладёт, `render` заливает через `frame.device`/`frame.queue`, как [`SkinPass::update`]/[`ShadowPass::update`]).
    pub(super) pending_grid_overlay: Option<GridOverlayLayers>,
    /// Содержимое [`Self::set_visibility_contours`] до следующего [`Self::render`]; отдельный канал, потому что конусы меняются независимо от слоёв гексов (у тех свой кэш-ключ).
    pub(super) pending_visibility_contours: Option<Vec<ContourStroke>>,
    /// Экранный интерфейс — картинки И текст одним проходом (порядок по дереву виджетов); строится при первом [`Self::render`]. Живёт рядом с проходами, а не в [`PreparedLevel`]: интерфейсные ресурсы — не данные уровня (`SurfaceMgr`/`FontMgr` в оригинале — синглтоны процесса, `dword_70EAA8`/`dword_70E848`).
    pub(super) ui_pass: Option<crate::level::ui_pass::UiPass>,
    /// Что [`Self::set_ui`] поставил на следующий [`Self::render`].
    pub(super) pending_ui: crate::level::ui::UiFrame,
    /// Что поставил [`Self::set_curtain`] — `Clear` из `sub_474CC0`.
    pub(super) pending_curtain: bool,
    /// Тройки `(индекс персонажа, позиция, facing_degrees)` от [`Self::set_character_transform_override`], ещё не применённые [`Self::render`]. Несколько записей одного индекса применяются по порядку (видна последняя); `GameScene` ставит одну за кадр (ходит одно тело, `ActiveMovement`).
    pub(super) pending_character_overrides: Vec<(usize, Vec3, f32)>,
    /// Пары `(индекс дроу, матрица)` от [`Self::set_draw_model_override`] до следующего [`Self::render`].
    pub(super) pending_draw_model_overrides: Vec<(usize, [f32; 16])>,
    /// Приживлённые оверрайды матриц дроу (из [`Self::pending_draw_model_overrides`]); живут до пересоздания [`GpuLevel`], сцена пушит анимируемые детали КАЖДЫЙ кадр, так что после пересборки карта восстанавливается сама.
    pub(super) draw_model_overrides: BTreeMap<usize, [f32; 16]>,
    /// Отсекать ли draw'ы целиком вне пирамиды видимости (картинка та же; выключатель — для проверки «с отсечением == без»).
    pub(super) view_culling: bool,
    /// Счётчики последнего основного прохода ([`DrawCounters`]); `Cell`, потому что проход кодируется по `&self`.
    pub(super) draw_counters: std::cell::Cell<DrawCounters>,
    /// `set_scattered_items` положил, [`Self::render`] зальёт в [`SkinPass`]. Виды — `Arc`'ами (ресурсы строит только [`SkinPass`]), список — КАЖДЫЙ кадр: `[GameScene::world_drops]` — живое состояние, слепок загрузки его не видит.
    pub(super) pending_scattered_items:
        Option<(Vec<Arc<ScatteredItemKind>>, Vec<ScatteredItemDraw>)>,
    /// Пары `(индекс персонажа, действие)` от [`Self::set_character_action_override`]. В отличие от трансформа (остаётся навсегда, `SkinPass::set_transform`) действие — разовый запрос «переключить сейчас», не покадровый пин: `GameScene` пушит запись на каждое реальное переключение (повтор того же действия — no-op, `idle::should_restart`) и ещё одну, на `Action::Stay`, в момент остановки (`active_movement_action`/`take_stopped_movement_action`).
    pub(super) pending_character_action_overrides: Vec<(usize, Action)>,
    /// Те же заказы смены действия с ВЫБРАННЫМ логикой вариантом клипа (сущность `+0x160` оригинала). Единственный писатель — смерть ([`crate::level::scene::GameScene::lay_corpse`]); номер доезжает и до пересборки, труп играет один клип смерти.
    pub(super) pending_character_action_clip_overrides: Vec<(usize, Action, Option<usize>)>,
    /// `(номер рисуемого тела, строка, с какого показания часов, вариант клипа)` — [`Self::restore_character_action_override`] в очереди. Применяется ПЕРЕД [`Self::pending_character_action_overrides`]: это восстановление ПРОШЛОГО состояния, заказ того же кадра ложится поверх. Вариант: `None` у живых, `Some` у трупа.
    pub(super) pending_character_action_restores: Vec<(usize, Action, f32, Option<usize>)>,
    /// Пары `(индекс персонажа, пулы клипов стойки)` от [`Self::set_character_stance_pools_override`]. Как действие — разовый запрос: пулы остаются, пока их не сменят; `GameScene` пушит одну запись на смену стойки.
    pub(super) pending_character_stance_pools: Vec<(usize, StancePools)>,
    /// Пары `(индекс персонажа, держимый вид)` от [`Self::set_character_held_kind_override`]; одна запись на реальную смену (сцена сверяет с прошлым пушем, `SkinPass::set_held_kind` отказывает no-op и со своей стороны).
    pub(super) pending_character_held_kinds: Vec<(usize, Option<usize>)>,
    /// Пары `(индекс персонажа, вид облика)` от [`Self::set_character_kind_override`]; одна запись на реальную смену облика (броня надета/снята).
    pub(super) pending_character_kinds: Vec<(usize, usize)>,
    /// Тело, которое НЕ рисуется, потому что из его глаз смотрят — ≙ `sub_445B70` («режим камеры `2` И модель равна `dword_70E844`»); проверка в шаге отрисовки модели `sub_443EA0` снимает вместе с телом и предмет в руке.
    /// Индекс — РИСУЕМОГО тела, как у соседних пушей, не индекс РАЗМЕЩЕНИЯ (`Camera::attached_body`): на `china_town` (рисуется `68` из `71`) пропадал бы посторонний, а тот, из чьих глаз смотрят, оставался (REGLAMENT §6).
    pub(super) hidden_character: Option<usize>,
    /// РИСУЕМЫЕ тела, которых сторона игрока ещё не видела на карте (туман войны): кадр не рисует их ни в проходе тел, ни в тенях. Сцена ставит КАЖДЫЙ кадр ([`Self::set_unseen_characters`]); читается в [`Self::render`] на месте, pending не нужен.
    pub(super) unseen_characters: std::collections::HashSet<usize>,
    /// РИСУЕМЫЕ тела, которым дроссель анимации `Person::update` не действует: нарисованные и в кадре камеры. Ставится каждый кадр ([`Self::set_unthrottled_characters`]), применяется в [`Self::render`] перед обновлением населения.
    pub(super) unthrottled_characters: Vec<usize>,
}

/// Один ли снимок [`PreparedLevel::shadow_material`] — по тождеству (`Arc::ptr_eq`), как все защиты снимка в [`GpuLevel::render`]: ловит подмену всего [`PreparedLevel`] без пересоздания [`GpuLevel`], а не структурно равные материалы.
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

/// Один слот [`GridPassSetup`] из разрешённого [`GridLayerMaterial`] или `None`. Функция, а не замыкание: вывод должен заимствовать время жизни `material`.
pub(super) fn grid_layer_setup<'a>(
    material: &'a Option<GridLayerMaterial>,
    name: &'a str,
) -> Option<GridLayerSetup<'a>> {
    material.as_ref().map(|material| GridLayerSetup {
        name,
        texture: &material.texture,
        blend: blend_state(pipeline_blend(material.blend)),
        // UV-масштаб шипнутых слоёв — `super::grid_pass::UV_SCALE` (`1.0`); у оригинала поле слоя, порт протаскивает так же.
        uv_scale: crate::level::grid_pass::UV_SCALE,
    })
}

impl GpuLevel {
    /// `clock_seconds` — уровневые часы порта (recon `ANIMATION-AND-COLOR.md`, `dword_70D960`): монотонные секунды, передаваемые явно (капчуры и тесты фиксируют анимацию, `level_capture.rs`), `GameScene` двигает свою копию раз в кадр в `tick`.
    /// `gamma` — `system.video.gamma`, уже зажатая в `[GAMMA_MIN, GAMMA_MAX]` (`VideoConfig::gamma`): показатель тон-кривой present/blit (recon `LIGHTING-AND-GAMMA.md` Q2, формула в `present_blit.wgsl`).
    /// Ореолы, вошедшие в последний кадр, и число треугольников их теста окклюзии; `None` без ореолов.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn halo_stats(&self) -> Option<(usize, usize)> {
        self.halo_pass
            .as_ref()
            .map(|halos| (halos.visible_count(), halos.occluder_triangles()))
    }

    /// Системы частиц уровня и спрайты, выданные в последний кадр; `None` без частиц.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn particle_stats(&self) -> Option<(usize, usize)> {
        self.particle_pass
            .as_ref()
            .map(|particles| (particles.len(), particles.drawn_sprites()))
    }

    /// Сколько спрайтов СОБЫТИЙНЫХ эффектов попало в последний кадр — по нему проверяется, что выстрел или взрыв дошли до экрана (гейт на логике менеджера зелёный и когда рендер её не читает). `None` — прохода событийных эффектов нет.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn event_effect_stats(&self) -> Option<usize> {
        self.event_particle_pass
            .as_ref()
            .map(ParticlePass::event_sprites)
    }

    /// Спрайты событийных эффектов на СЛЕДУЮЩИЙ кадр по имени материала (`level::effects::EffectManager::sprites_by_material`); GPU не трогается (вызывающий кладёт, `render` заливает). Материал вне таблицы эффектов молча пропускается — оригинал молча выходит на ненайденный ключ.
    pub fn set_event_effect_sprites(&mut self, groups: Vec<(String, Vec<ParticleSprite>)>) {
        // YOLO «современные взрывы»: делит спрайты `render`, где строится YOLO-проход; выключенная галка идёт прежним путём.
        if crate::core::yolo::flag(crate::core::config::YOLO_MODERN_EXPLOSIONS_KEY) {
            self.modern_fx_pending = Some(groups);
            return;
        }
        self.modern_fx_pending = None;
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

    /// Размер населения и суммарные число вершин и индексов по всем кускам (для сводок и тестов, как [`Self::halo_stats`]/[`Self::particle_stats`]); `None`, если тел нет. Почему индексы отдельно от вершин — [`SkinPass::stats`].
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn character_stats(&self) -> Option<(usize, usize, usize)> {
        self.character_pass.as_ref().map(SkinPass::stats)
    }

    /// Сколько тел сейчас в проходе населения (0 без прохода).
    #[must_use]
    pub fn character_instance_count(&self) -> usize {
        self.character_pass
            .as_ref()
            .map_or(0, |pass| pass.stats().0)
    }

    /// Сводка тела `index` для снимка сцены ([`SkinPass::character_snapshot`]); `None` — тела нет.
    #[must_use]
    pub fn character_snapshot(
        &self,
        index: usize,
        clock_seconds: f32,
    ) -> Option<crate::level::skin_pass::CharacterSnapshot> {
        self.character_pass
            .as_ref()?
            .character_snapshot(index, clock_seconds)
    }

    /// Мировые вершины деформированной позы тела `index` (после последнего `render`); пусто, если тела нет.
    #[must_use]
    pub fn character_world_points(&self, index: usize) -> Vec<glam::Vec3> {
        self.character_pass
            .as_ref()
            .filter(|pass| index < pass.stats().0)
            .map_or_else(Vec::new, |pass| {
                pass.character_world_vertices(index).collect()
            })
    }

    /// Габарит (нижний и верхний углы) деформированной позы нарисованного тела `index` в мире, после последнего `render`; `None` — тела нет или оно ещё не позировано. Без выделения памяти: один проход по вершинам. Нужен выбору курсором: оригинал трассирует ПОЗИРОВАННУЮ сетку, у лежащего трупа это плоский ящик, а не стоячий цилиндр.
    #[must_use]
    pub fn character_world_aabb(&self, index: usize) -> Option<([f32; 3], [f32; 3])> {
        let pass = self
            .character_pass
            .as_ref()
            .filter(|pass| index < pass.stats().0)?;
        let mut low = glam::Vec3::splat(f32::INFINITY);
        let mut high = glam::Vec3::splat(f32::NEG_INFINITY);
        let mut any = false;
        for point in pass.character_world_vertices(index) {
            low = low.min(point);
            high = high.max(point);
            any = true;
        }
        any.then(|| (low.to_array(), high.to_array()))
    }

    /// Поза тела `index` для трассы пули ([`SkinPass::character_world_posed`]): мировые треугольники текущей позы (`RealEntity::trace`, {ДИЗ 0x44A9C0} → `sub_4B29D0`) и ящик по их углам, собранные один раз на кадр. `None` — нет населения, индекс за ним или поза ещё не построена.
    #[must_use]
    pub fn character_world_posed(
        &self,
        index: usize,
    ) -> Option<&crate::level::skin_pass::PosedWorld> {
        self.character_pass.as_ref()?.character_world_posed(index)
    }

    /// Грубый ящик тела `index` для отсева лучей ([`SkinPass::character_loose_aabb`]): содержит позу, не заставляя считать вершины тела вне кадра. `None` — тела или позы нет.
    #[must_use]
    pub fn character_loose_aabb(&self, index: usize) -> Option<([f32; 3], [f32; 3])> {
        self.character_pass.as_ref()?.character_loose_aabb(index)
    }

    /// Скиннинг тел на видеокарте или на процессоре ([`SkinPass::set_gpu_skinning`]); возвращает действующий режим (`false` и без прохода тел). Картинка от режима не зависит, до округления float.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn set_gpu_skinning(&mut self, on: bool) -> bool {
        self.character_pass
            .as_mut()
            .is_some_and(|pass| pass.set_gpu_skinning(on))
    }

    /// Включает или выключает отсечение draw'ов по пирамиде видимости (по умолчанию включено; картинка от него не зависит).
    pub fn set_view_culling(&mut self, enabled: bool) {
        self.view_culling = enabled;
    }

    /// Счётчики последнего основного прохода: сколько draw'ов отброшено и сколько вызовов/смен состояния ушло.
    #[must_use]
    pub fn draw_counters(&self) -> DrawCounters {
        self.draw_counters.get()
    }

    /// Доля разрешения кадра для мира, в процентах ([`RENDER_SCALE_MIN`]`..=100`, зажимается). Цель мира пересоздаётся на ближайшем `render`; показ растягивает её на весь кадр, интерфейс остаётся в полном разрешении. Камера, выбор под курсором и позиции эффектов от масштаба не зависят: проекция берёт пропорции кадра, а не цели.
    pub fn set_render_scale(&mut self, percent: u32) {
        self.render_scale = percent.clamp(RENDER_SCALE_MIN, 100);
    }

    /// Разрешение, в котором рисуется мир, когда игрок выбрал его меньше экрана ([`world_target_size`]); `None` — по кадру. Как и масштаб 3D, растягивается на кадр билинейно, интерфейс остаётся в разрешении экрана.
    pub fn set_world_resolution(&mut self, resolution: Option<(u32, u32)>) {
        self.world_resolution = resolution;
    }

    /// Передаёт проходу населения живой `game.anispeed` ([`SkinPass::set_anispeed`]). Зовёт `crate::level::scene::GameScene` сразу после создания: сцена читает `system.cfg`, а этот проход обязан масштабировать время клипа тем же значением, иначе ноги бежали бы одной скоростью, а путь — другой (скорость корневого движения — `movement::walking_speed`). Без населения — no-op.
    pub fn set_anispeed(&mut self, anispeed: f32) {
        if let Some(pass) = self.character_pass.as_mut() {
            pass.set_anispeed(anispeed);
        }
    }

    /// Где в мире стоит именованная кость тела `index` после последнего [`SkinPass::update`] ([`SkinPass::character_bone_world`] — матрица и причины `None`). Единственное, что камере «из глаз бойца» нужно от GPU-стороны; чистое чтение.
    #[must_use]
    pub fn character_bone_world(&self, index: usize, bone: &str) -> Option<glam::Mat4> {
        self.character_pass
            .as_ref()?
            .character_bone_world(index, bone)
    }

    /// Где НАРИСОВАННОЕ тело `index` стоит сейчас ([`SkinPass::character_position`]) — чтобы не вернулось расхождение «логическое место против нарисованного»: пересборка строит инстансы из слепка загрузки, сцена обязана заново сообщить живые места (`GameScene::all_body_transforms`).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn character_position(&self, index: usize) -> Option<glam::Vec3> {
        self.character_pass.as_ref()?.character_position(index)
    }

    /// Параллельное ли перестроение теней ([`ShadowPass::set_parallel`]); результат от него не зависит. Без прохода теней — no-op.
    pub fn set_shadow_parallel(&mut self, enabled: bool) {
        if let Some(shadows) = self.shadow_pass.as_mut() {
            shadows.set_parallel(enabled);
        }
    }

    /// `(загрузок слоёв, байт, пропущенных перестроений)` теней с создания ([`ShadowPass::silhouette_uploads`]); `None` без прохода теней.
    #[must_use]
    pub fn shadow_uploads(&self) -> Option<(u64, u64, u64)> {
        self.shadow_pass
            .as_ref()
            .map(ShadowPass::silhouette_uploads)
    }

    /// Сколько персонажей с нарисованной тенью (всё население — `ShadowPass` никого не гасит); `None` без прохода теней.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn shadow_stats(&self) -> Option<usize> {
        self.shadow_pass.as_ref().map(ShadowPass::len)
    }

    /// Что [`Self::render`] нарисует поверх готового кадра при СЛЕДУЮЩЕМ вызове; заменяет прошлое целиком (как [`Self::set_grid_overlay`]). `device`/`queue` не нужны: картинки и атласы глифов заливаются внутри [`Self::render`] и кэшируются по ключу.
    pub fn set_ui(&mut self, frame: crate::level::ui::UiFrame) {
        self.pending_ui = frame;
    }

    /// ≙ `Clear`, открывающий слот рендера `HiddenMovementScreen` (`sub_474CC0`, `0x474CC0`): при поднятой шторе готовый мир выбрасывается, кадр чёрный до интерфейса. Контракт как у [`Self::set_ui`]; пушится оттуда же (`GameScene::render`).
    pub fn set_curtain(&mut self, curtain: bool) {
        self.pending_curtain = curtain;
    }

    /// Просил ли последний [`Self::set_curtain`] чёрный кадр (шов тестов).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn curtain(&self) -> bool {
        self.pending_curtain
    }

    /// Сколько квадов глифов нарисовал последний [`Self::render`] — тест убеждается, что текст дошёл до GPU, а не потерян из-за шрифта.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn text_glyphs_drawn(&self) -> usize {
        self.ui_pass
            .as_ref()
            .map_or(0, crate::level::ui_pass::UiPass::glyphs_drawn)
    }

    /// Сколько КАРТИНОЧНЫХ квадов (виджетная половина того же счётчика).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn ui_pictures_drawn(&self) -> usize {
        self.ui_pass
            .as_ref()
            .map_or(0, crate::level::ui_pass::UiPass::pictures_drawn)
    }

    /// Оба вместе.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn ui_quads_drawn(&self) -> usize {
        self.ui_pass
            .as_ref()
            .map_or(0, crate::level::ui_pass::UiPass::quads_drawn)
    }

    /// Сколько различных интерфейсных текстур в кэше оверлея.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn ui_textures_cached(&self) -> usize {
        self.ui_pass
            .as_ref()
            .map_or(0, crate::level::ui_pass::UiPass::textures_cached)
    }

    /// Записывает содержимое тактической гекс-накладки, которое [`Self::render`] зальёт и нарисует при СЛЕДУЮЩЕМ вызове; GPU не трогает (вызывающий кладёт, `render` заливает). Несколько вызовов подряд стоят как последний (`Self::pending_grid_overlay`). Не в сигнатуре [`Self::render`] намеренно: какие гексы подсвечены — живое состояние игры (`GameScene`: отряд/сетка/переключатели), неизменяемый общий [`PreparedLevel`] его не несёт, а параметр заставил бы все вызовы (капчуры корпуса, `examples/shoot.rs`) его протаскивать.
    pub fn set_grid_overlay(&mut self, layers: GridOverlayLayers) {
        self.pending_grid_overlay = Some(layers);
    }

    /// Штрихи белых контуров зон видимости (`sub_443FA0`, материал `purewhite`) для пятого слота пасса меток при следующем [`Self::render`]. Пустой список (конусы выключены) — легально: слот перестаёт рисоваться, повторная заливка «пусто» бесплатна ([`GridPass::update_contours`]).
    pub fn set_visibility_contours(&mut self, strokes: Vec<ContourStroke>) {
        self.pending_visibility_contours = Some(strokes);
    }

    /// Геометрия уровня, на которую ложатся тени персонажей ({ДИЗ `vt[17]`}, `crate::logic::shadow_cast`); без неё (или `None`) тень — плоский четырёхугольник на земле. Зовёт сцена сразу после создания (та же геометрия, что у проекции декалей).
    pub fn set_shadow_geometry(
        &mut self,
        geometry: Option<std::sync::Arc<crate::logic::world_trace::WorldTrace>>,
    ) {
        if let Some(shadows) = self.shadow_pass.as_mut() {
            shadows.set_geometry(geometry);
        }
    }

    /// Ставит СВОЮ мировую позицию/курс тела поверх загрузочных `position`/`facing_degrees` из [`PreparedLevel::characters`]; [`Self::render`] применяет при следующем вызове (`SkinPass::set_transform`) до `update` прохода.
    ///
    /// `index` индексирует [`PreparedLevel::characters`], а НЕ `crate::level::scene::PopulationPlacement`: неотрисованные тела (торговцы, несобравшиеся скины) в `characters` не попадают, нумерации расходятся (на `china_town` `71` против `68`). Переводчик один — `crate::level::scene::GameScene::drawn_body`; в обход него двигается чужая модель.
    ///
    /// Клип НЕ меняется — только жёсткое положение/поворот ([`SkinPass::set_transform`]); ходок (`GameScene`) каждый кадр зовёт вместе с ним [`Self::set_character_action_override`], вместе они двигают И анимируют ходящее тело.
    pub fn set_character_transform_override(
        &mut self,
        index: usize,
        position: [f32; 3],
        facing_degrees: f32,
    ) {
        self.pending_character_overrides
            .push((index, Vec3::from_array(position), facing_degrees));
    }

    /// Ставит в очередь матрицу модели дроу `draw_index` — визуальная половина анимации детали уровня (створка двери), в представлении `PreparedDraw::model` (engine `Matrix3` через [`super::camera::engine_matrix3_to_glam`](crate::level::camera::engine_matrix3_to_glam)). [`Self::render`] применяет ко ВСЕМ стадиям дроу; оверрайд живёт до следующего вызова для того же индекса, сцена пушит КАЖДЫЙ кадр, поэтому пересборка уровня сама восстанавливается.
    ///
    /// `draw_index` — по `prepared.draws` в нумерации сборки уровня (legacy-пакеты, multipass, смежные `merge`); переводчик один — статическая сборка `crate::level::scene`.
    pub fn set_draw_model_override(&mut self, draw_index: usize, model: [f32; 16]) {
        self.pending_draw_model_overrides.push((draw_index, model));
    }

    /// Модели лежащих предметов ЭТОГО кадра (вызывающий кладёт, [`Self::render`] заливает); сцена зовёт КАЖДЫЙ кадр (`[GameScene::world_drops]` — живое состояние), пересборка ничего не теряет. `kinds` — виды, на которые ссылаются `items` ([`ScatteredItemDraw::kind`]); повтор известного вида (`Arc::ptr_eq`) бесплатен, GPU-ресурсы строит только [`SkinPass`] при первом появлении вида — как у оригинала, скин предмета грузится при создании `ScatteredItem` (`{ДИЗ 0x40F350}`).
    pub fn set_scattered_items(
        &mut self,
        kinds: Vec<Arc<ScatteredItemKind>>,
        items: Vec<ScatteredItemDraw>,
    ) {
        self.pending_scattered_items = Some((kinds, items));
    }

    /// Шов: сколько моделей лежащих предметов и видов вошло в ПОСЛЕДНИЙ кадр; `None` — кадра ещё не было.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn scattered_item_stats(&self) -> Option<(usize, usize)> {
        self.character_pass
            .as_ref()
            .map(|characters| characters.scattered_item_stats())
    }

    /// Рисуемые тела, перешедшие `Stay -> Lazy` за прошедший [`Self::render`] ([`SkinPass::take_lazy_entries`]); сцена играет им реплику «скучает».
    pub fn take_lazy_entries(&mut self) -> Vec<usize> {
        self.character_pass
            .as_mut()
            .map(SkinPass::take_lazy_entries)
            .unwrap_or_default()
    }

    /// Запрос телу `index` переключиться на `action` сейчас (`SkinPass::set_character_action`: внешнее переключение `sub_448B40`); применяет следующий [`Self::render`], GPU не трогается; `index` как у [`Self::set_character_transform_override`].
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn set_character_action_override(&mut self, index: usize, action: Action) {
        self.pending_character_action_overrides
            .push((index, action));
    }

    /// Заказ смены действия С ВЫБРАННЫМ вариантом клипа — `+0x160` оригинала (`{ДИЗ 0x44A107..0x44A10E}`), который порт держит на стороне логики. Живой писатель один — смерть (`GameScene::lay_corpse`): вариант клипа смерти выбирается один раз и обязан доезжать до рендера и в этот кадр, и при каждой пересборке. `None` в `clip` — играть нечего (пустая death-ячейка): заказ остаётся, инстанс сам отфолбэкает. Применяется в [`Self::render`] вместе с [`Self::set_character_action_override`], ПОСЛЕ восстановлений.
    pub fn set_character_action_clip_override(
        &mut self,
        index: usize,
        action: Action,
        clip: Option<usize>,
    ) {
        self.pending_character_action_clip_overrides
            .push((index, action, clip));
    }

    /// Ставит в очередь ВОССТАНОВЛЕНИЕ движения тела `index`: «уже играет `action`, начатое на `since_clock`» (отличия от [`Self::set_character_action_override`] — `SkinPass::restore_character_action`; зовёт `GameScene::all_body_actions` из ветки СБОРКИ уровня). `fixed_clip` — вариант клипа со стороны логики; у живых `None` (перебирает инстанс), у трупа — номер клипа смерти.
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

    /// Какую строку матрицы клипов тело `index` играет сейчас и с какого показания часов — шов, пара к [`Self::character_stance_pools`]; виден применённый, а не поставленный в очередь.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn character_action(&self, index: usize) -> Option<(Action, f32)> {
        self.character_pass.as_ref()?.character_action(index)
    }

    /// Шов: какую пару (строка, клип в строке) тело `index` играет сейчас — `+0x160` оригинала, снятый с рендера ПОСЛЕ применения пушей.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn character_clip(&self, index: usize) -> Option<(Action, usize)> {
        self.character_pass.as_ref()?.character_clip(index)
    }

    /// Запрос телу `index` переключиться на пулы клипов другого блока стойки сейчас (`SkinPass::set_character_stance_pools`: `sub_449800`, вся анимационная сторона смены стойки оригинала); применяет следующий [`Self::render`]; `index` как у [`Self::set_character_action_override`].
    pub fn set_character_stance_pools_override(&mut self, index: usize, pools: StancePools) {
        self.pending_character_stance_pools.push((index, pools));
    }

    /// Меняет ОБЛИК тела `index` на вид `kind` (`SkinPass::set_character_kind`: `sub_449430`, смена брони); применяет следующий [`Self::render`] ДО обновления населения; `kind` индексирует [`PreparedLevel::character_kinds`]. Разовый запрос «переключить сейчас», пересборка уровня его теряет — сцена переустанавливает ([`crate::level::scene::GameScene::all_body_kinds`]).
    pub fn set_character_kind_override(&mut self, index: usize, kind: usize) {
        self.pending_character_kinds.push((index, kind));
    }

    /// Какой вид рисует тело `index` сейчас (применённое, не поставленное в очередь) — шов проверок.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn character_kind(&self, index: usize) -> Option<usize> {
        self.character_pass.as_ref()?.character_kind(index)
    }

    /// Ставит ПРЕДМЕТ в правой руке тела `index` (`SkinPass::set_held_kind`: `GraphHuman` slot 9 кормит моделью АКТИВНОГО предмета, не слота `3`); применяет следующий [`Self::render`]; `kind` индексирует [`PreparedLevel::character_kinds`], как [`PlacedCharacterInstance::held_kind`]. `None` — пустая рука. Разовый запрос «переключить сейчас», не покадровый пин.
    pub fn set_character_held_kind_override(&mut self, index: usize, kind: Option<usize>) {
        self.pending_character_held_kinds.push((index, kind));
    }

    /// Тело, которое рендер не рисует, потому что из его глаз смотрят ([`Self::hidden_character`], `sub_445B70`). Индекс — РИСУЕМОГО тела; переводит вызывающий (`GameScene::drawn_body`).
    pub fn set_hidden_character(&mut self, drawn: Option<usize>) {
        self.hidden_character = drawn;
    }

    /// Что скрыто сейчас ([`Self::set_hidden_character`]) — шов.
    #[must_use]
    pub fn hidden_character(&self) -> Option<usize> {
        self.hidden_character
    }

    /// РИСУЕМЫЕ тела, которых кадр НЕ рисует (туман войны): враги, ещё не замеченные игроком. Ставится КАЖДЫЙ кадр, применяется в [`Self::render`]: проход тел ([`SkinPass::draw_with_hidden`]) и тени ([`ShadowPass::set_unseen`]) читают одно множество. «Чёрных клеток» тумана нет — гейт только сущностей, как у оригинала.
    pub fn set_unseen_characters(&mut self, drawn: &[usize]) {
        self.unseen_characters = drawn.iter().copied().collect();
    }

    /// РИСУЕМЫЕ тела, у которых дроссель `0.333` с в `sub_44AF50` не действует: флаги `+0x249` («нарисовано») и `+0x248` («в кадре») оба подняты. Ставится КАЖДЫЙ кадр.
    pub fn set_unthrottled_characters(&mut self, drawn: Vec<usize>) {
        self.unthrottled_characters = drawn;
    }

    /// Какую строку матрицы клипов тело `index` играет сейчас — тот же шов, что `Self::character_held_kind`, с той же оговоркой про применённое состояние ([`Self::set_character_stance_pools_override`]).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn character_stance_pools(&self, index: usize) -> Option<StancePools> {
        self.character_pass.as_ref()?.character_stance_pools(index)
    }

    /// Гексов на слот накладки (`[path, front, joint, land]`, порядок `super::grid_pass::GridOverlayLayers::slots`); `[0, 0, 0, 0]`, если материал накладки не разрешился. Шов для тестов и диагностики.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn grid_stats(&self) -> [usize; 4] {
        self.grid_pass.as_ref().map_or([0; 4], GridPass::stats)
    }

    /// Отрезки белого контура (`purewhite`), залитые последним [`Self::render`] — шов пятого слота, как [`Self::grid_stats`].
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn contour_stats(&self) -> usize {
        self.grid_pass
            .as_ref()
            .map_or(0, GridPass::contour_segments)
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub const fn stats(&self) -> GpuStats {
        self.stats
    }
}
