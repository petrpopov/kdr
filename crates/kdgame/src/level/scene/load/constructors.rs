//! Загрузка уровня: конструкторы `GameScene` и главный конструктор `load_from_bytes_with_trace_and_phase_and_incoming`.

use crate::level::scene::*;

impl GameScene {
    /// Reads and validates the data-selected start level without inventing a fallback map.
    pub fn start_level(assets: &Assets) -> Result<String, AssetError> {
        assets.start_level()
    }

    /// Loads a complete level document and render preparation without touching a wgpu device.
    /// Population resolves as if no `-phase` flag had been given -- see [`Self::load_with_phase`].
    pub fn load(assets: Rc<Assets>, level_name: &str) -> Result<Self, GameLoadError> {
        Self::load_with_phase(assets, level_name, None)
    }

    /// [`Self::load`] plus the campaign phase the level's population should resolve against
    /// (`crate::core::cli::LaunchOptions::phase`) -- `None` behaves exactly like [`Self::load`]
    /// always did (population then defaults to phase `0`, [`load_population`]'s own doc).
    pub fn load_with_phase(
        assets: Rc<Assets>,
        level_name: &str,
        phase: Option<u32>,
    ) -> Result<Self, GameLoadError> {
        let level_bytes = assets
            .level_bytes(level_name)
            .map_err(GameLoadError::Asset)?;
        Self::load_from_bytes_with_phase(assets, level_name, &level_bytes, phase)
    }

    /// Builds CPU-only scene data from caller-supplied level bytes. Shader and texture
    /// resources still resolve through `assets`; this permits corpus callers to validate
    /// a specific mounted map file without a same-name asset reread. Population resolves as if no
    /// `-phase` flag had been given -- see [`Self::load_from_bytes_with_phase`].
    pub fn load_from_bytes(
        assets: Rc<Assets>,
        level_name: &str,
        level_bytes: &[u8],
    ) -> Result<Self, GameLoadError> {
        Self::load_from_bytes_with_phase(assets, level_name, level_bytes, None)
    }

    /// [`Self::load_from_bytes`] plus the campaign phase override -- see [`Self::load_with_phase`].
    pub fn load_from_bytes_with_phase(
        assets: Rc<Assets>,
        level_name: &str,
        level_bytes: &[u8],
        phase: Option<u32>,
    ) -> Result<Self, GameLoadError> {
        let mut load_trace = LevelTrace::default();
        Self::load_from_bytes_with_trace_and_phase(
            assets,
            level_name,
            level_bytes,
            &mut load_trace,
            phase,
        )
    }

    /// Builds CPU-only scene data and records the original-relative progress phases at the points
    /// this loader reaches them.  Deferred M2 sections deliberately complete immediately.
    /// Population resolves as if no `-phase` flag had been given -- see
    /// [`Self::load_from_bytes_with_trace_and_phase`].
    pub fn load_from_bytes_with_trace(
        assets: Rc<Assets>,
        level_name: &str,
        level_bytes: &[u8],
        load_trace: &mut LevelTrace,
    ) -> Result<Self, GameLoadError> {
        Self::load_from_bytes_with_trace_and_phase(
            assets,
            level_name,
            level_bytes,
            load_trace,
            None,
        )
    }

    /// [`Self::load_from_bytes_with_trace`] plus the campaign phase override -- the phase
    /// [`load_population`]'s one and only spawn pass runs at, i.e. the original's `dword_70FD68`.
    /// `None` behaves exactly like the pre-M4.6 loader always did: population resolves against
    /// phase `0`, which is also what `sub_54DD60` writes into that global on entering a new episode.
    ///
    /// No squad is ever carried in through this entry point -- [`Self::squad`] always forms fresh
    /// from THIS level's own spawn table (see that field's own doc). Only
    /// [`Self::go_through_exit`] ever constructs an [`Incoming`], through the private
    /// [`Self::load_from_bytes_with_trace_and_phase_and_incoming`] this delegates to with `None`.
    ///
    /// Carries no settings of its own to pass down -- unlike [`Self::load_debug`] (the real game's
    /// only entry point), no caller of this loader has ever supplied a `system.cfg`, so it resolves
    /// every registry-gated field against [`SystemConfig::default`] (every key at its `sub_4908A0`
    /// registered default), same as a fresh install with no settings file on disk at all.
    pub fn load_from_bytes_with_trace_and_phase(
        assets: Rc<Assets>,
        level_name: &str,
        level_bytes: &[u8],
        load_trace: &mut LevelTrace,
        phase: Option<u32>,
    ) -> Result<Self, GameLoadError> {
        Self::load_from_bytes_with_trace_and_phase_and_incoming(
            assets,
            level_name,
            level_bytes,
            load_trace,
            phase,
            None,
            None,
            &SystemConfig::default(),
            &mut ignore_load_progress,
        )
    }

    /// Reads `level_name`'s bytes off `assets` and loads it as the destination of a real level
    /// transition (`Self::go_through_exit`'s `ExitOutcome::Arrives` arm): the ONLY caller that ever
    /// constructs an [`Incoming`], and therefore the only path where [`Self::squad`] carries
    /// through unchanged instead of being formed fresh (see that field's own doc).
    ///
    /// `system_config` is always the OLD scene's own [`GameScene::system_config`] -- see
    /// [`Self::go_through_exit`]'s call site -- so a level transition mid-session reuses the exact
    /// settings the session started with, rather than re-reading `system.cfg` off disk.
    ///
    /// `progress` — приёмник загрузочной полосы. Он ЖИВОЙ и на этом пути: `on_event` отдаёт
    /// [`Self::go_through_exit`] свой `SceneCtx::present`, тот заворачивает этот вызов в
    /// [`crate::shell::loading_screen::with_loading_screen`], и переход между картами показывает
    /// тот же экран, что и запуск игры (запись «полоса молчит» из `KNOWN_DIVERGENCES.md` снята
    /// 2026-08-16).
    pub(in crate::level::scene) fn load_arriving(
        assets: Rc<Assets>,
        level_name: &str,
        incoming: Incoming,
        system_config: &SystemConfig,
        progress: LoadProgressSink<'_>,
    ) -> Result<Self, GameLoadError> {
        let level_bytes = assets
            .level_bytes(level_name)
            .map_err(GameLoadError::Asset)?;
        let mut load_trace = LevelTrace::default();
        Self::load_from_bytes_with_trace_and_phase_and_incoming(
            assets,
            level_name,
            &level_bytes,
            &mut load_trace,
            None,
            Some(incoming),
            // A level entered by walking through an exit never carries `-give` (M5.7's own doc:
            // the flag is a level-load-time gallery tool, not campaign state to carry forward).
            None,
            system_config,
            progress,
        )
    }

    /// [`Self::load_from_bytes_with_trace_and_phase`]'s real body, plus the squad-carry-over
    /// argument neither it nor any other public loader ever supplies (they all pass `None`,
    /// preserving their exact pre-existing behavior) -- only [`Self::load_arriving`] passes `Some`.
    /// `give` is likewise `None` from every caller except [`Self::load_debug`] -- see
    /// [`DebugOptions::give`]'s own doc.
    ///
    /// `system_config` is the settings this load must resolve every registry-gated field against
    /// (lightmaps, hidden-movement checkboxes, `anispeed`, `game.type`/difficulty, `game.environment`,
    /// camera speed, tactical-marker flags -- everything this function used to call
    /// [`SystemConfig::load`] for). It is CALLER-supplied rather than read from disk here: the real
    /// game reads `system.cfg` exactly once, at process start
    /// (`crate::shell::app::run`), and every level load/transition for the rest of the session reuses
    /// that same value -- see [`GameScene::system_config`]'s own field doc. A caller with no real
    /// settings to give (in practice every test/example that does not go through `shell::app::run`)
    /// passes [`SystemConfig::default`], which resolves every key to `sub_4908A0`'s registered
    /// default, exactly like a fresh install with no `system.cfg` on disk at all.
    ///
    /// `progress` — приёмник загрузочной полосы ([`LoadProgressSink`]). Он получает ФАЗУ и долю
    /// внутри неё; всё, что связано с числами `Scripts/loadprogress.txt`, живёт в
    /// [`super::load_progress`], а не здесь.
    ///
    /// # ⚠️ Порядок эмиссий здесь НЕ совпадает с порядком оригинала
    ///
    /// Оригинал (`sub_41EF70`, [`super::trace::LEVEL_LOAD_STAGES`]) идёт
    /// `level → geom → pass → obj → lght → eff → sound → end`, порт —
    /// `level → geom → obj → lght → end → eff → pass → sound`: у него проходимость (`.grid`)
    /// читается ПОСЛЕ эффектов, а сборка статического уровня (`assemble_static_level`, шаг
    /// «кэширование») — сразу за лайтмапом. Фазы посажены на шаги ПО СМЫСЛУ, а сам загрузчик
    /// не переставлен: перестановка ради красивого порядка была бы правкой поведения ради
    /// отчёта. Расхождение записано в `crates/kdgame/oracle/KNOWN_DIVERGENCES.md`.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::level::scene) fn load_from_bytes_with_trace_and_phase_and_incoming(
        assets: Rc<Assets>,
        level_name: &str,
        level_bytes: &[u8],
        load_trace: &mut LevelTrace,
        phase: Option<u32>,
        incoming: Option<Incoming>,
        give: Option<&str>,
        system_config: &SystemConfig,
        progress: LoadProgressSink<'_>,
    ) -> Result<Self, GameLoadError> {
        load_trace
            .level_enter(level_name)
            .map_err(GameLoadError::Trace)?;
        // Шаг «шейдеры»: набор карты, `effects.shader`, `units.shader`. У оригинала на этой фазе
        // в статусе стоит голое имя уровня без суффикса (`str_res` = `%s`).
        enter_load_stage(load_trace, progress, LoadStage::Level)?;
        let document =
            LevelDocument::parse(level_name, level_bytes).map_err(GameLoadError::Document)?;
        let mut diagnostics = BTreeSet::new();
        let shader = load_level_shader_or_fallback(&assets, level_name, &mut diagnostics)?;
        // Шаг «геометрия»: разбор `general/basis` в отрисовываемые куски.
        enter_load_stage(load_trace, progress, LoadStage::Geometry)?;
        // Render from `general/basis` — the stream the original itself renders — and fall back to
        // the MASCEV04 floor repositories only for a document that declares no such section. The
        // repositories keep decoding either way: they still feed tracing and the corpus gate.
        let (geometry_source, pieces, bounds) = match document.basis.as_ref() {
            Some(basis) => {
                // `general/basis` supersedes the floor-basis repositories, but NOT the placed
                // objects: the original loads those from a separate section (step 13) and draws
                // them on top of the world geometry.
                //
                // Шаг «объекты» объявляется ЗДЕСЬ, а не до `match`: в этой ветке расстановка
                // объектов — отдельный вызов, и фаза обязана стоять ровно перед ним.
                enter_load_stage(load_trace, progress, LoadStage::Objects)?;
                let objects = project_placed_objects(&document);
                let bounds = objects
                    .iter()
                    .fold(basis_bounds(basis), |bounds, (_, render, _)| {
                        obb_union(&bounds, &render.bounds)
                    });
                let mut pieces: Vec<(RenderPiece, Floor, Option<PartTag>)> =
                    project_basis_geometry(basis)?
                        .into_iter()
                        .map(|(piece, floor)| (piece, floor, None))
                        .collect();
                // Placed objects carry no `general/basis` floor tag at all, so they get an explicit
                // `Unassigned` floor rather than a silent default -- they stay visible no
                // matter which floor(s) the level scene's toggle selects.
                // Куски анимируемой детали метятся, чтобы сборка вернула их
                // индексы дроу и локальные матрицы — на них сцена кладёт выборку дорожки.
                // Метятся теперь ВСЕ размещённые куски (дорожки — `None` у
                // статичных): сборке нужен индекс дроу каждого размещения, чтобы разрушение
                // нашло, чью геометрию опустошать.
                for (placement, render, local_worlds) in objects {
                    for (index, piece) in render.pieces.into_iter().enumerate() {
                        let local = local_worlds
                            .as_ref()
                            .and_then(|worlds| worlds.get(index).copied());
                        let part = PartTag { placement, local };
                        pieces.push((piece, Floor::Unassigned, Some(part)));
                    }
                }
                ("general/basis", pieces, bounds)
            }
            None => {
                // Фолбэк без `general/basis`: одна и та же функция строит и пол, и размещённые
                // объекты, разнести их на два шага нечем. Фаза «объекты» всё равно эмитится
                // РОВНО ОДИН раз на любом пути — иначе трасса на этой ветке не досчиталась бы
                // стадии, а полоса замерла бы на левом крае геометрии.
                enter_load_stage(load_trace, progress, LoadStage::Objects)?;
                let renders = project_static_and_placed_meshes(&document);
                let bounds = renders.iter().fold(Obb3::empty(), |bounds, placed| {
                    obb_union(&bounds, &placed.render.bounds)
                });
                // This fallback path carries no floor classification of its own (see
                // `project_basis_geometry`'s doc comment); its geometry is `Unassigned` too, so it
                // stays visible under every `FloorVisibility` setting.
                // Метки анимируемых деталей — как в главной ветке выше;
                // метится КАЖДЫЙ размещённый кусок (`local: None` у статичных).
                let mut pieces: Vec<(RenderPiece, Floor, Option<PartTag>)> = Vec::new();
                for placed in renders {
                    let PlacedMeshes {
                        render,
                        placement,
                        local_worlds,
                    } = placed;
                    for (index, piece) in render.pieces.into_iter().enumerate() {
                        let local = local_worlds
                            .as_ref()
                            .and_then(|worlds| worlds.get(index).copied());
                        let part = placement.map(|placement| PartTag { placement, local });
                        pieces.push((piece, Floor::Unassigned, part));
                    }
                }
                ("transient/floors", pieces, bounds)
            }
        };
        // system.video.lightmaps (default 1, sub_4908A0) gates the atlas exactly as the original
        // does; with it off, or on a map that ships none, the base-only pipeline runs.
        //
        // `system_config` is this function's PARAMETER now, not a fresh read off disk -- see this
        // function's own doc for why.
        let video_config = system_config.video();
        let lightmaps_enabled = video_config.lightmaps;
        // `PLAN.md` A2 ≙ `sub_50DC20`: the checkbox word the computer turn's mask is built from,
        // read off the settings registry instead of being guessed. All ten default to `1`.
        let hidden_movement_checkboxes = hidden_movement::checkboxes(|key| system_config.flag(key));
        // A3 ≙ `game.anispeed` (`0x441FE4`, every `Person`/`Vehicle` ctor). Read ONCE here and
        // handed to both halves that need it -- see `GameScene::anispeed`'s own doc for why
        // feeding only one of them is the defect this replaces.
        let anispeed = system_config.float("game.anispeed");
        let lightmap_summary;
        let mut halo_summary = "none".to_owned();
        let mut particle_summary = "none".to_owned();
        let mut character_summary = "none".to_owned();
        let mut shadow_summary = "none".to_owned();
        // Шаг «освещение» — УСЛОВНЫЙ, под тем же ключом, что и сам атлас. У оригинала весь блок
        // лайтмапов стоит под `if (sub_48F550("system.video.lightmaps"))`, и при выключенных
        // лайтмапах фаза `ld_loadlevellght` не эмитится ВОВСЕ: полоса прыгает с `0.27` сразу на
        // `0.4` (спека §1.3). Гейт здесь ровно тот же `lightmaps_enabled`, что и у `match` ниже,
        // и НЕ включает наличие атласа в документе: карта без лайтмапа у оригинала фазу всё
        // равно проходит, просто грузить в ней нечего.
        if lightmaps_enabled {
            enter_load_stage(load_trace, progress, LoadStage::Lightmap)?;
        }
        let lightmap = match (lightmaps_enabled, document.lightmap.as_ref()) {
            (true, Some(atlas)) => {
                lightmap_summary = format!("{}x{}", atlas.width, atlas.height);
                if let Some(bogus) = atlas.declared_size_mismatch {
                    diagnostics.insert(format!(
                        "lightmap header declares size {bogus} but the dimensions require \
                         {}; using the dimensions",
                        atlas.rgba.len() / 4 * 3
                    ));
                }
                Some(atlas.clone().into_texture().map_err(GameLoadError::Asset)?)
            }
            (false, Some(_)) => {
                lightmap_summary = "off".to_owned();
                None
            }
            (_, None) => {
                lightmap_summary = "none".to_owned();
                None
            }
        };
        // Шаг «кэширование...» (`ld_loadlevelend`) — сборка статического уровня: куски,
        // материалы, текстуры сводятся в один `PreparedLevel`. В оригинале это последняя фаза
        // первой половины, у порта она приходится сюда; порядок не переставлен, расхождение
        // записано в доке этой функции и в `KNOWN_DIVERGENCES.md`.
        enter_load_stage(load_trace, progress, LoadStage::Cache)?;
        let mut assembly = assemble_static_level(&assets, pieces, bounds, &shader, lightmap)?;
        // Детали уровня с непустой дорожкой ключей — визуальная половина дверей.
        // Индексы дроу даёт сборка ([`StaticAssembly::anim_draws`]); имя и дорожки —
        // размещение. Это порт-локальный список: у оригинала дорожка живёт внутри каждого
        // `DynObject` (`+2168`), у порта детали сцены и логика дверей разделены, и этот
        // вектор — их стык.
        let anim_parts: Box<[AnimatedPart]> = {
            let anim_draws = std::mem::take(&mut assembly.anim_draws);
            document
                .object_placements
                .iter()
                .enumerate()
                .filter(|(_, placement)| !placement.anim.is_empty())
                .map(|(index, placement)| AnimatedPart {
                    name: placement.name().unwrap_or_default().to_ascii_lowercase(),
                    tracks: placement.anim.clone(),
                    draws: anim_draws.get(&index).cloned().unwrap_or_default(),
                })
                .collect()
        };
        // Индексы дроу КАЖДОГО размещения (а не только анимируемого) — тем же
        // приёмом, что `anim_draws` выше. Сцена держит их ради разрушения: скрыть объект —
        // значит опустошить геометрию его дроу в слепке уровня.
        let object_draws = std::mem::take(&mut assembly.object_draws);
        // KDR-107-двери: у каждой анимируемой детали — её грани в СЫРОМ кадре меша, по
        // одному [`WorldTrace`] на дроу (порядок параллелен [`AnimatedPart::draws`]). Запрос
        // видимости переводит сегмент обратной к `выборка дорожки × локальная` матрицей —
        // тот же ход, что у оригинала ([ДИЗ sub_427D40]: сегмент × обратной +611, грани в
        // сыром кадре, sub_4B29D0), и открытая створка перестаёт резать луч сама, физически
        // уехав из проёма. Плюс список дроу деталей: из СТАТИЧНОГО vision-трейса они уходят
        // ([`vision_trace_geometry`]) — октодерево оригинала дверей не содержит вовсе.
        let anim_skip_draws: Vec<usize> = anim_parts
            .iter()
            .flat_map(|part| part.draws.iter().map(|(draw_index, _)| *draw_index))
            .collect();
        let door_vision: Box<[Box<[WorldTrace]>]> = anim_parts
            .iter()
            .map(|part| {
                part.draws
                    .iter()
                    .map(|(draw_index, _)| {
                        WorldTrace::build(draw_raw_triangles(&assembly.prepared, *draw_index))
                    })
                    .collect()
            })
            .collect();
        // Task 7 (design doc §6): skybox loading and placement. Recon
        // `MULTIPASS-AND-SKY.md` Q4 -- ordinary six-face geometry, referenced per level by
        // `Scripts/levels.txt`'s `Longshot` column. Every way that reference can be absent or
        // unusable is tolerated (`load_skybox` never returns an error): this only ever adds a
        // diagnostic, never fails the level.
        // A3 ≙ `game.environment` (`0x413AA3`): the six faces are engine-synthesized and always
        // present, gated ONLY by this key -- `neg/sbb/and 6` stores either `6` (face count) or `0`
        // into `LongShot+2004`, i.e. the whole cube or nothing at all. Registered default `1`, so a
        // stock install has a sky; a `system.cfg` that turns it off gets `load_skybox` skipped
        // entirely, which is this port's "zero faces".
        let environment_enabled = system_config.flag("game.environment");
        if !environment_enabled {
            diagnostics.insert("no skybox: game.environment 0".to_owned());
        }
        if let Some(sky) = environment_enabled
            .then(|| load_skybox(&assets, level_name, bounds, &mut diagnostics))
            .flatten()
        {
            assembly.prepared = assembly
                .prepared
                .merge(sky.prepared)
                .map_err(GameLoadError::Prepare)?;
            assembly.material_count += sky.material_count;
            assembly.fallback_count += sky.fallback_count;
            assembly.triangle_count += sky.triangle_count;
            assembly.folded_count += sky.folded_count;
            assembly.general_multipass_count += sky.general_multipass_count;
        }
        // Halo sprites (`recon/HALO-EFFECTS.md`) and particle systems (`level/particles.rs`), both
        // resolved from the same `general/floors/*/effect/*` placements. Every failure here is
        // tolerable and reported: a level without its effect table, or without a sprite material,
        // renders exactly as it did before rather than refusing to load.
        //
        // ⛔ Шаг «эффекты» — тот самый, чей диапазон в оригинале ЧУЖОЙ: `[ДИЗ 0x41FB3F]` читает
        // пару кэша `(0.4, 0.5)` вместо своей `(0.37, 0.385)`, отчего полоса тут прыгает вперёд,
        // а на следующем шаге едет назад. Воспроизводится в `LoadStage::range_index`, не здесь.
        enter_load_stage(load_trace, progress, LoadStage::Effects)?;
        let effects = load_effects(
            &assets,
            &document,
            video_config.effects_quality,
            &mut diagnostics,
        );
        if let Some(material) = effects.halo_material {
            let count = effects.halos.len();
            assembly.prepared = assembly
                .prepared
                .with_halos(effects.halos, material)
                .map_err(GameLoadError::Prepare)?;
            halo_summary = count.to_string();
        }
        if !effects.particles.is_empty() {
            let particles: usize = effects
                .particles
                .iter()
                .map(|placed| placed.system.particle_count())
                .sum();
            particle_summary = format!("{}({particles}p)", effects.particles.len());
            assembly.prepared = assembly
                .prepared
                .with_particles(effects.particles, effects.particle_materials)
                .map_err(GameLoadError::Prepare)?;
        }
        // Блок D: и материалы под боевые эффекты — безусловно, как и сетка ниже. Карта, не
        // разместившая ни одного партикля, всё равно должна уметь показать взрыв.
        if !effects.event_particle_materials.is_empty() {
            assembly.prepared = assembly
                .prepared
                .with_event_particle_materials(effects.event_particle_materials)
                .map_err(GameLoadError::Prepare)?;
        }
        // The tactical hex overlay's four materials -- engine-wide content, resolved
        // unconditionally (unlike halos/particles above, this never depends on the level's own
        // `general/floors/*/effect/*` placements at all).
        assembly.prepared = assembly
            .prepared
            .with_grid_materials(load_grid_materials(&assets, &mut diagnostics))
            .map_err(GameLoadError::Prepare)?;
        // The level's whole population. `grid` is kept around on `Self` afterward so
        // `-entry N` (`Self::aim_camera_at_entry`) never has to re-read/re-parse the same `.grid`
        // a second time. Every reason population can legitimately resolve to nothing (no grid, no
        // spawn table, a body's skin/species/clip data failing to resolve) is tolerated by
        // `load_population` itself (diagnosed, not failed) -- mirrors `load_effects`'s own "every
        // gap is reported, none of them fails the level" contract.
        // Шаг «проходимость»: `models/<карта>.grid` — та самая сетка, ради которой у оригинала
        // существует фаза `ld_loadlevelpass`. У него она третья, у порта — предпоследняя.
        enter_load_stage(load_trace, progress, LoadStage::Pass)?;
        let (grid, grid_diagnostic) = load_grid(&assets, level_name);
        if let Some(reason) = &grid_diagnostic {
            diagnostics.insert(format!("no population: {reason}"));
        }
        // Sealed once here, alongside the raw parse -- see `GameScene::sealed_grid`'s own doc for
        // why this must not be redone on every `grid_overlay_layers` call.
        let mut sealed_grid = grid.clone().map(SealedGrid::seal);
        // Реестр проходимости строится РАСШИРЕННЫМ допуском — нефлагированные
        // `ManObjName`-следы мебели (не лифт, след ≤ [`crate::logic::doors::WIDENED_MAX_CELLS`],
        // имя без флагированной части на этой карте — 4-хвост: следы двойных имён рвали
        // живые проходы) запечатываются на загрузке и освобождаются
        // использованием/разрушением. У
        // оригинала такие блоки не admittятся ни в один реестр, и файл оставляет их
        // проходимыми («сквозь помойные баки», «Лорис сквозь коробки», коробочный штабель
        // каморки) — дыра данных, не движка; расхождение записано в
        //
        // Баг владельца #7: РАЗМЕЩЕНИЯ-ДВЕРИ расширением не запечатываются.
        // Нефлагированный след двери — открытый ПРОЁМ, который оригинал никогда не
        // запечатывает (реестр `sub_532750` берёт только флаг), а расширение брало и его:
        // `edoor` h_house (вход жилого дома — «нельзя зайти в дом», run.log 2026-09-24:
        // 2026/1949/1952 недостижимы из 1954), `door01` command (левый коридор штаб-
        // квартиры синдиката: 347/348 из 139), `doorlast` command, `Door_08` suburbia.
        // Дверной предикат — [`objects::LevelObject::is_door`] (дверной `use`-тип или
        // «door» в мешe/имени); флагированные двери идут рукой оригинала и не трогаются.
        let door_placements: std::collections::BTreeSet<String> = document
            .object_placements
            .iter()
            .map(objects::LevelObject::from_placement)
            .filter(|object| object.is_door() && !object.name.is_empty())
            .map(|object| object.name)
            .collect();
        if !door_placements.is_empty() {
            eprintln!(
                "kdr: {} door placement name(s) stay unsealed by the widened admission \
                 (баг 7: двери-проёмы не мебель)",
                door_placements.len()
            );
        }
        // Built off the SEALED grid, since that is the table a door's edge writes land in.
        let mut level_doors = sealed_grid
            .as_ref()
            .map_or_else(doors::Doors::default, |sealed| {
                doors::Doors::from_grid_admitting_excluding(sealed, &door_placements)
            });
        // Баг владельца #6b: проход алиасинга — каждое `use`-размещение
        // получает в реестре ПСЕВДОНИМ своего имени на уже существующие клетки (след AABB,
        // пересечённый с реестром; `depot01a` → клетка решётки `griddoor`). Корпус и
        // запечатка не меняются — это алиас существующих клеток, а не новый допуск; клип
        // алиасу даст проход `max_clip_seconds` ниже (детали размещения с тем же `Name`).
        if let Some(sealed) = sealed_grid.as_ref() {
            alias_placement_names(&mut level_doors, sealed, &document.object_placements);
        }
        // `sub_436100`'s tail: every cell-blocking object seals its own cells the moment the
        // level's entities are built, over BOTH the `.grid`'s authored costs and the loader's
        // seal. Wired here, before the first `PassField::compute`, because the shipped grids do
        // NOT spell these cells shut -- 6398 of 7251 of them parse fully passable, which is why
        // the port walked squads through closed doors and parked drones under garbage bins.
        if let Some(sealed) = sealed_grid.as_mut() {
            level_doors.seal_all(sealed.door_edges_mut());
        }
        // Длительности клипов дверей — из дорожек ключей записей объектов
        // ([ДАН], `docs/audit/recon-door-animation.md`, прибавка 2026-09-05). Детали одной
        // двери — это placements с одним `Name`; оригинал берёт максимум по деталям
        // (`sub_426740`, `cmovbe` в цикле) — `max_clip_seconds` делает то же.
        // Лифты — тот же проход даёт их живые фазы ([`doors::Door`] как носитель
        // арифметики KDR-97/90) и клипы; клетки собирает [`doors::LiftCells::from_grid`].
        let lift_cells = sealed_grid
            .as_ref()
            .map_or_else(doors::LiftCells::default, |sealed| {
                doors::LiftCells::from_grid(sealed)
            });
        let mut lifts: BTreeMap<String, doors::Door> = lift_cells
            .names()
            .map(|name| {
                (
                    name.to_owned(),
                    doors::Door {
                        name: name.to_owned(),
                        open: false,
                        forced: false,
                        clip_seconds: 0.0,
                        moving_until: 0.0,
                        phase_from: 0.0,
                        target: 0.0,
                        move_started: 0.0,
                        move_seconds: 0.0,
                    },
                )
            })
            .collect();
        if !lifts.is_empty() {
            for placement in &document.object_placements {
                if let Some(name) = placement.name() {
                    if let Some(lift) = lifts.get_mut(&name.to_ascii_lowercase()) {
                        lift.clip_seconds = lift.clip_seconds.max(placement.anim_seconds());
                    }
                }
            }
            // ⛔ Начальную перестановку (ctor `sub_437550` зовёт `sub_437A10` раз при
            // создании) порт НЕ повторяет: она требует индекса ЭТАЖА (`owner+108+2436`),
            // которым авторская карта задаёт начальное положение лифта, а он не разведан.
            // Рёбра переписываются первым юзом (правило 0.6, надбавка от авторских высот);
            // расхождение «начальное состояние лифта» — в KNOWN_DIVERGENCES.
            eprintln!(
                "kdr level {level_name}: {} lift(s) registered: {} (ElevatorProperty, \
                 sub_437550/sub_437A10)",
                lifts.len(),
                lift_cells
                    .names()
                    .map(|name| format!(
                        "{name} ({}+{})",
                        lift_cells
                            .group(name)
                            .map_or(0, |group| group.platform.len()),
                        lift_cells.group(name).map_or(0, |group| group.shaft.len())
                    ))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
        for placement in &document.object_placements {
            if let Some(name) = placement.name() {
                level_doors.max_clip_seconds(name, placement.anim_seconds());
            }
        }
        // Баг владельца #4: при входе восстанавливается ТОЛЬКО мемо
        // «уже употреблено» дерева 1 `level_objects_data` (`sub_57A760`, клик-путь
        // `sub_56FE80`) — на нём коротит гейт употребления (`sub_57A7F0`). ВОТ ОТКРЫТОСТЬ НЕ
        // ВОССТАНАВЛИВАЕТСЯ: байт фазы каждой двери читал бы `sub_524280` → `Entity::SetOpen`,
        // но чтение скользящей секции `levels.dat` на нормальных перезаходах МИМО — и обычная
        // клик-открытая дверь запирается каждый заход **[ВЕЩ]** (дверь к Сам-Ли, наблюдение
        // владельца #4; разбор 2026-09-24 §3). «Навсегда открытой» дверь делают только
        // триггеры `_doors.act`. Стоит ПОСЛЕ `seal_all` (запечатка загрузки остаётся) и ПОСЛЕ
        // `max_clip_seconds`. Записи память здесь НЕ делает — только метки живого реестра.
        let remembered_used = crate::logic::door_memory::used_names();
        if !remembered_used.is_empty() {
            for name in &remembered_used {
                level_doors.mark_used(name);
            }
            eprintln!(
                "kdr level {level_name}: door memo restored -- {} used object(s) \
                 (levels.dat level_objects_data, sub_57A760)",
                remembered_used.len()
            );
        }
        // The squad this scene ends up with: the SAME one it was handed, if any (never re-formed --
        // `GameScene::squad`'s own doc), or an empty one when there is no grid at all to form or
        // land anybody against (a level whose grid fails to parse loses no squad member that was
        // never rendered here in the first place; it simply carries nothing forward either).
        let mut squad = Squad::default();
        // `None` when there is no grid at all (nothing was placed, so nothing can be
        // repriced), and when `unit_inv.txt` itself failed to load -- see `GameScene::unit_inv`.
        let mut unit_inv = None;
        // Empty when no grid was loaded at all -- then no body exists to hold an item either.
        let mut item_tables = ItemTables::default();
        // Кеш клипов прохода (наполняется внутри `if let Some(population)` ниже).
        let mut clip_caches = ClipCaches::default();
        // `item_sets.txt` этого захода — хозяин хранилищ контейнеров
        // и resolver имён наборов для bring-ската живьём.
        let mut item_sets = ItemSets::default();
        // Пороги уровней; настоящий читается вместе с населением ниже, деградация —
        // единственный порог 0 (у всех уровень 0, повышение не приходит никогда).
        let mut level_thresholds =
            crate::logic::experience::LevelThresholds::parse(b"0").expect("порог 0 читается");
        // Likewise -- with no body placed, no `hold_model` was ever uploaded.
        let mut prop_kinds: BTreeMap<String, usize> = BTreeMap::new();
        // Likewise -- with no grid there is no body to have a faction or a morale.
        let mut alignment_graph = alignment::Alignment::default();
        let mut panic_table = panic::PanicTable::default();
        // R3: общий список сущностей уровня. Пуст, когда сетки нет вовсе: тогда и тела ни
        // одного, а регистрировать в реестре кроме тел трёх видов нечего.
        //
        // `R4a2`: он же и единственный хозяин тел — нагрузка записи есть тело ([`Body`]).
        //
        // **`R8`: он же АРЕНДОВАННЫЙ у держателя** ([`super::entities`], модуль — там протокол
        // и `[ДИЗ 0x516550]`): на переходе аренда возвращает реестр уходящей карты с телами
        // отряда и их номерами, на чистом запуске — новый пустой. Сносы захода идут ниже,
        // перед расстановкой ([`level_enter_sweep`]).
        let mut entities: registry::Registry<Body> = crate::level::entities::lease();
        // Unlike the tables above this one has nothing to do with the grid: `sub_448F40` reads it
        // on first use, not per level, and a level with no bodies still has an audible world.
        // CP1251 in the description cells never reaches a lookup key -- every scheme and event
        // name in the file is ASCII.
        //
        // Шаг «звуки»: звуковые схемы уровня и источники звука самой карты (`U8`).
        enter_load_stage(load_trace, progress, LoadStage::Sounds)?;
        // U8, как у брата-эффекта выше (`load_effects`): запись узла `sound`, которую порт не
        // смог прочитать, — это ТИШИНА там, где у оригинала звук. Считать её и не показывать
        // означало бы завести поле ради тестов, поэтому счётчик едет в сводку загрузки.
        // `[ДАН]` на всех 32 шипнутых картах здесь ноль.
        if !document.deferred_sound_placements.is_empty() {
            diagnostics.insert(format!(
                "{} sound source(s) unreadable",
                document.deferred_sound_placements.len()
            ));
        }
        let sound_schemes = match assets.asset_bytes("scripts/species/sounds.txt") {
            Ok(bytes) => sound::SoundSchemes::parse(&String::from_utf8_lossy(&bytes)),
            Err(error) => {
                diagnostics.insert(format!("species sound schemes: {error}"));
                sound::SoundSchemes::default()
            }
        };
        // W1: cue-таблица UI-звуков ≙ ленивая инициализация `SndPlayerImp` (флаг
        // `dword_70FEE8` + читатель `sub_557790` при первом `sub_558BF0`). Нечитаемый файл —
        // та же деградация, что у схем выше: тишина всех пяти точек W1, а не падение уровня.
        let logic_sounds = match crate::logic::logic_sounds::LogicSounds::load(&assets) {
            Ok(sounds) => sounds,
            Err(error) => {
                diagnostics.insert(format!("logic sounds: {error}"));
                crate::logic::logic_sounds::LogicSounds::default()
            }
        };
        // `load_effects` parses the same file, but only when the map places a static effect, and
        // it drops the table when it is done. Impact and explosion sounds are named by systems no
        // placement mentions (`hit_small_sparks`, `model_destruct`, ...), so the table has to
        // outlive the load and exist on maps with no placed effects at all.
        let effect_table = match assets.effects_table_text() {
            Ok(text) => EffectTable::parse(&text),
            Err(error) => {
                diagnostics.insert(format!("no effect sounds: {error}"));
                EffectTable::default()
            }
        };
        // C4 ≙ part of spawner slot 11 `sub_54DD60`, and it runs BEFORE anybody is placed because
        // the number it settles -- the campaign PHASE -- is what selects which spawn-table rows the
        // pass below takes (`recon-script-09` §3.2, `recon-script-06` §4.3 «где место проводки»).
        //
        // `Campaign::enter_level` reads this level's `levels.txt` row: the episode, the eight exits,
        // and whether the phase stands or is zeroed (it survives inside one episode and resets the
        // moment the player lands in another).
        //
        // **Where the phase now comes from.** Until C4 it came from the `-phase` flag alone and
        // did not survive a map change at all. It now comes from the CAMPAIGN, and `-phase` keeps
        // working as what it always was -- a debug override -- by being applied on top, AFTER
        // `enter_level` has had its say (otherwise a flagged phase would be wiped by an episode
        // change). `GameScene::campaign_phase` still stores the FLAG, not the effective value:
        // `debug_flags.rs` measures exactly that.
        // Баг владельца #6a: смена ЭПИЗОДА нужна стирке `levels.dat`
        // (`sub_5106E0` пересоздаёт ФАЙЛ пустым), но НЕ памяти счётчиков: чистил бы их только
        // `sub_579DA0` (событие 4), а он СПИТ **[ВЕЩ]** — в вещдоке 2026-09-24 записи трёх карт
        // одной партии лежат вперемешку, `lor` жив после `phase(1)`. Счётчики вечны в пределах
        // партии; см. доку [`crate::logic::kills`].
        let episode_before =
            crate::logic::campaign::peek(crate::logic::campaign::Campaign::episode).unwrap_or(0);
        let effective_phase = {
            let table = LevelTable::load(&assets);
            if let Err(error) = table.as_ref() {
                diagnostics.insert(format!("campaign: cannot read levels.txt: {error}"));
            }
            crate::logic::campaign::with(|campaign| {
                if let Ok(table) = table.as_ref() {
                    campaign.enter_level(level_name, table);
                }
                if let Some(value) = phase {
                    campaign.set_phase(i32::try_from(value).unwrap_or(i32::MAX));
                }
                campaign.phase()
            })
        };
        let episode_after =
            crate::logic::campaign::peek(crate::logic::campaign::Campaign::episode).unwrap_or(0);
        let episode_changed = episode_before != episode_after;
        eprintln!(
            "kdr level {level_name}: campaign episode {} phase {effective_phase}{}",
            crate::logic::campaign::peek(crate::logic::campaign::Campaign::episode).unwrap_or(0),
            if phase.is_some() {
                " (-phase override)"
            } else {
                ""
            }
        );
        // ОДИН генератор на весь запуск игры, как два слова в `.data` оригинала.
        // На первой карте запуска он заводится здесь — целочисленный поток от часов, вещественный
        // от единицы (`Lehmer::at_process_start`, разбор в `crate::logic::rng`); на каждой
        // следующей приезжает вместе с отрядом и камерой (`Incoming::rng`).
        //
        // ⛔ Прежде тут стояло `Lehmer::new(level_population_seed(level_name))` — зерно из хеша
        // ИМЕНИ УРОВНЯ. Выдумка порта: она давала одну и ту же раскладку расстановки при каждом
        // запуске, включая неудачную (оба бронеавтобуса вступительной сцены `h_house` в одном
        // углу зоны). У движка клетку выбирает целочисленный поток, посеянный `time64(NULL)`.
        let mut engine_rng = incoming
            .as_ref()
            .and_then(|value| value.rng)
            .unwrap_or_else(Lehmer::at_wall_clock);
        // **`R8`: сносы захода на карту** — `[ДИЗ 0x54E267]` (событие 1, `UsualLevelEnter`
        // `sub_5107C0`) стоит ДО расстановки `[ДИЗ 0x54E294]`. Разбор каждого прохода — в доке
        // [`level_enter_sweep`]. Новая игра (список точек входа пуст — у порта это `incoming ==
        // None`) и карта без сетки вместо него получают полную стёрку, там же разобрано почему.
        //
        // Стёрка новой игры И расстановка ходят через живой синглтон убитых
        // [`crate::logic::kills`] — стёрка обязана опустошить его ДО расстановки (иначе первая же
        // расстановка новой игры родит записи счётчиков, которые тут же сотрутся), а расстановка —
        // читать и ДОПОЛНЯТЬ его (Count — find-or-create). Два ПОСЛЕДОВАТЕЛЬНЫХ захвата: держать
        // один на оба блока нельзя — внутри стоит `?`, а замыкание наружу из RefCell живое
        // заимствование не унесёт.
        // Финальный тик первой половины: «первая половина дошла до конца, полоса на правом
        // крае диапазона кэша, то есть на 0.5» — за ним начинается вторая (U7 ниже).
        progress(ProgressTick::Stage(LoadStage::Cache, 1.0));
        // U7: первая эмиссия второй половины — `Begin` (локально 0.0 → глобально 0.50).
        // Оригинал начинает вторую половину конструктором `UsualLogicFrame` (`sub_50C4C0`,
        // `[ДИЗ 0x50C5CE]`), то есть сразу после первой половины загрузчика.
        progress(ProgressTick::Logic(LogicStage::Begin, 0.0));
        // U7: «сколько уже живёт» — [ДИЗ sub_510530/sub_50DD10]: проход реестра
        // `(0x700, 0xFF, 0x3B0000)`, снятый ДО сноса захода: emit 4 на `0x54E25B` стоит
        // раньше emit 1 (`UsualLevelEnter`, `0x54E274`) в `sub_54DD60`. При переходе между
        // картами в счёт входят все тела ПРЕДЫДУЩЕЙ карты, которых заход вот-вот сотрёт —
        // это оригинал, и пересаженные единицы полосу двигают именно поэтому.
        let living_at_spawn_start = i32::try_from(
            entities
                .walk(registry::ANY_KIND, registry::ANY_TEAM, registry::ANY_PLACE)
                .count(),
        )
        .unwrap_or(i32::MAX);
        crate::logic::kills::with(|kills| {
            // Место события 4 (`sub_579DA0`): у живого оригинала здесь чистился бы список и
            // перечитывалось поколение — но обработчик СПИТ [ВЕЩ] (разбор 2026-09-24), и
            // `begin_level` у порта no-op: счётчики вечны в пределах партии. Дверь стоит до
            // стёрки и расстановки — шина оригинала шла именно здесь.
            kills.begin_level(effective_phase, episode_changed);
            level_enter_sweep(&mut entities, incoming.is_some() && grid.is_some(), kills);
        });
        // Дисковая половина `saves\levels.dat`. Чтение при входе — раньше всего
        // (файл применяется только к нетронутым синглтонам свежего процесса, см.
        // [`crate::logic::levels_dat`]); стирание — на новой игре и смене эпизода
        // (`sub_5106E0`). Запись живёт на УХОДЕ с карты, не здесь.
        crate::logic::levels_dat::restore_if_fresh();
        // Стирание стоит ПОСЛЕ чтения: стёрка новой игры обязана увидеть файл, чтобы стереть
        // и его (оригинал пересоздаёт levels.dat пустым той же дверью события 1).
        if !incoming.is_some() || episode_changed {
            crate::logic::levels_dat::erase();
        }
        // Баг #4: вход в уровень НЕ трогает множество «уже употреблено» (дерево 1
        // чистит только новая игра, `sub_579D50`); смена эпизода пересоздаёт пустым лишь ФАЙЛ
        // `levels.dat` (`sub_5106E0` — стёрт выше), не память. `begin_level` — no-op, шов
        // документирует место шины.
        crate::logic::door_memory::begin_level(episode_changed);
        // §A6: память разрушений входом не трогается (чистит только новая игра) —
        // та же шина, что у памяти дверей.
        crate::logic::destroyed_memory::begin_level(episode_changed);
        if let Some(grid) = grid.as_ref() {
            let population = crate::logic::kills::with(|kills| {
                load_population(
                    &assets,
                    level_name,
                    grid,
                    effective_phase,
                    incoming.as_ref(),
                    give,
                    system_config,
                    // Spawner slot 11: the level load. A scripted pass (slot 12) comes later, out of
                    // `GameScene::script_spawn`.
                    None,
                    &mut engine_rng,
                    &mut diagnostics,
                    // `R8`: тела отряда читаются отсюда, из живого реестра — груз больше не возят
                    // (`Incoming::carried_bodies` упразднено).
                    &entities,
                    // Счётчики убитых и поимённые вета — из живого синглтона.
                    kills,
                    // U7: «сколько уже живёт» (счёт снят ВЫШЕ, до сноса) и приёмник полосы.
                    living_at_spawn_start,
                    progress,
                )
            });
            character_summary = population.summary;
            squad = population.squad;
            let mut pass_placements: Vec<Option<PopulationPlacement>> =
                population.placements.into_iter().map(Some).collect();
            // 2026-08-14 (round 3): `PreparedLevel::with_characters` appends the population's
            // kinds to whatever the level already had and offsets `kind`/`held_kind` by that count.
            // `GameScene::prop_kinds` indexes the SAME list, so it needs the SAME offset —
            // measured off the prepared level rather than assumed zero, exactly the way
            // `with_characters` measures its own.
            let kind_offset = assembly.prepared.character_kinds.len();
            prop_kinds = population.prop_kinds;
            if kind_offset > 0 {
                for kind in prop_kinds.values_mut() {
                    *kind += kind_offset;
                }
                for placement in pass_placements.iter_mut().flatten() {
                    placement.drawn_prop_kind = placement.drawn_prop_kind.map(|k| k + kind_offset);
                }
            }
            // ⛔ Тот же приём, что и `kind_offset` строкой выше, и по той же причине:
            // `with_characters` ДОПИСЫВАЕТ население к тому, что у собранного уровня уже есть
            // (`PreparedLevel::merge` умеет принести тела из фрагмента), поэтому индекс рисуемого
            // тела смещается ровно на длину уже лежащего списка. Ноль на всех шипнутых картах —
            // измерено, но выведено, а не предположено.
            let character_offset = assembly.prepared.characters.len();
            let pass_drawn: Vec<Option<usize>> = population
                .drawn
                .into_iter()
                .map(|slot| slot.map(|index| index + character_offset))
                .collect();
            unit_inv = population.unit_inv;
            item_tables = population.item_tables;
            item_sets = population.item_sets;
            level_thresholds = population.level_thresholds;
            alignment_graph = population.alignment;
            panic_table = population.panic_table;
            // Кеш клипов прохода продлевает кеш сцены (см. док поля).
            for (key, pool) in population.clip_caches.pools {
                clip_caches.pools.insert(key, pool);
            }
            for (key, clip) in population.clip_caches.clips {
                clip_caches.clips.insert(key, clip);
            }
            for (key, species) in population.clip_caches.species {
                clip_caches.species.insert(key, species);
            }
            // `R4a1`: тела садятся по НОМЕРАМ СУЩНОСТЕЙ, и номер выдаёт реестр. Сцена только что
            // родилась, реестр пуст, поэтому номера идут подряд с единицы — то есть в том же
            // порядке, в каком проход расстановки сложил свой список.
            let mut pass_stock = population.trader_stock;
            let seated = seat_bodies(
                &mut entities,
                &population.entities,
                pass_placements,
                population.stance_pools,
                &pass_drawn,
                &mut pass_stock,
                // `R8`: тела отряда садятся В СВОИ слоты живого реестра, население — в дырки.
                &population.preassigned,
            );
            let placed_anyone = !population.characters.is_empty();
            // **`R8`: связать каждого бойца отряда с ЕГО телом — номером сущности.** Номер
            // приходит с КАРТЫ ПОСАДКИ ([`seat_bodies`] → `seated`): приехавший боец получает
            // свой прежний слот (тело не пересоздавалось — `[ДИЗ 0x5107C0]` записи не трогает),
            // боец без тела и отряд, сформированный таблицей этой карты, — свежевыданный. Пустой
            // список ([`PopulationAssembly::squad_member_bodies`]) значит «привязку не трогать» —
            // деградировавшая загрузка, где тела отряда остались лежать в реестре целыми.
            //
            // ⛔ Прежняя привязка (`bind_squad_bodies`) снимала номера со ВСЕХ и раздавала заново
            // обходом узкой маски — то есть ПЕРЕПРИСВАИВАЛА номера всему отряду при каждом заходе.
            // У оригинала такого шага нет: номер лежит в самой сущности с момента регистрации
            // (`[ДИЗ 0x516F35: mov [ecx+4], eax]`) и переживает карту вместе с ней. Функция
            // упразднена.
            for (member, index) in squad.members.iter_mut().zip(population.squad_member_bodies) {
                member.body = index.and_then(|index| seated.get(&index).copied());
            }
            if placed_anyone {
                assembly.prepared = assembly
                    .prepared
                    .with_characters(population.kinds, population.characters)
                    .map_err(GameLoadError::Prepare)?;
            }
            // Character shadows (`level/shadow_pass.rs`): only worth resolving at all when there is
            // a population to cast one -- an empty `population.characters` (no grid entries
            // resolved, or a level whose whole roster failed to load) leaves nothing for
            // `with_character_shadows` to attach to, so this stays "none" rather than resolving a
            // material and texture nobody will ever draw with.
            if placed_anyone {
                match resolve_shadow_material(&assets, video_config.shadow_rate, &mut diagnostics) {
                    Some(material) => {
                        shadow_summary = format!("complex(rate={}s)", material.shadow_rate);
                        assembly.prepared = assembly.prepared.with_character_shadows(material);
                    }
                    None => shadow_summary = "unresolved".to_owned(),
                }
            }
        } else if let Some(carried) = incoming.as_ref() {
            // No grid to land anybody against, but the squad itself is not this level's fault to
            // lose: it carries through unrendered rather than being silently dropped, the same way
            // `population.summary` already stays `"none"` here without that being an error.
            squad = carried.squad.clone();
        }
        // Здесь стоял ПУСТОЙ цикл: шесть стадий выстреливали подряд, уже после того, как всё
        // было загружено, с честным комментарием «потребители неактивны с M2». Шов был, работы
        // за ним не было. Теперь каждая из восьми фаз объявляется ровно перед своим шагом
        // (`enter_load_stage` выше). Финальный тик «полоса на правом крае диапазона кэша,
        // то есть на 0.5» переехал ВЫШЕ, на настоящий конец первой половины (U7: за ним
        // начинается вторая), — через трассу он не идёт намеренно: `LevelTrace` про фазу
        // `Cache` уже написал, и второй записью получил бы `DuplicateStage`; это та самая
        // причина, по которой полоса и трасса разведены на два канала (док `enter_load_stage`).
        diagnostics.append(&mut assembly.diagnostics);
        for diagnostic in diagnostics {
            eprintln!("kdr level {level_name}: {diagnostic}");
        }
        // Non-destructive: a session shares one `Assets` across every level it visits, so
        // clearing this on every load would hide it from a later whole-run consumer (the level
        // corpus test drains it once, for the grand total across every map).
        for (logical, resolved) in assets.texture_fallback_diagnostics() {
            eprintln!("kdr level {level_name}: texture fallback {logical} -> {resolved}");
        }
        // A placement this port cannot read is geometry it will not draw, so say so rather than
        // letting the summary read as complete coverage (`LevelDocument::deferred_object_placements`).
        if !document.deferred_object_placements.is_empty() {
            eprintln!(
                "kdr level {level_name}: {} object placement(s) skipped, trailing records too short for the static prefix",
                document.deferred_object_placements.len()
            );
        }
        eprintln!(
            "kdr level {level_name}: geometry={geometry_source} lightmap={lightmap_summary} halos={halo_summary} particles={particle_summary} character={character_summary} shadow={shadow_summary} static_repos={} placed_objects={} pieces={} triangles={} materials={} textures={} fallback={} folded={} general_multipass={}",
            document.static_meshes.len(),
            document.object_placements.len(),
            assembly.prepared.draws.len(),
            assembly.triangle_count,
            assembly.material_count,
            assembly.prepared.textures.len(),
            assembly.fallback_count,
            assembly.folded_count,
            assembly.general_multipass_count,
        );
        // **L7.** Камера садится не по габаритам уровня, а туда, где оригинал её и держит до
        // первого наведения — [`Camera::ENGINE_START_POSE`] (`[ДИЗ] sub_4B0FD0`: глаз `(0,0,0)`,
        // взгляд `+X` и 45° вниз). Это НЕ косметика: заход на уровень кончается наведением на
        // выделенного бойца ([`Self::select_on_level_entry`]), а сторону выбирает поиск
        // `sub_4939E0`, который берёт азимут из `цель − глаз`. Пока глаз стоял по габаритам карты,
        // сторона получалась своя, порта («у нас камера показывает героя спереди, в оригинале — со
        // спины»). Габариты по-прежнему нужны камере для дальней плоскости и орбиты — за это и
        // отвечает `from_bounds`, за текущую позу — `place_at` (сброс камеры на `F` остаётся
        // обзорной рамкой, это приём порта и его никто не отменял).
        let mut camera = Camera::from_bounds(&assembly.prepared.bounds);
        // L7-б: стартовая поза движка — только для ПЕРВОЙ карты за запуск. Дальше камера
        // приезжает с предыдущей ([`Incoming::camera_pose`], там же разбор, почему у оригинала
        // камеры «на карту» не бывает).
        camera.place_at(
            incoming
                .as_ref()
                .and_then(|incoming| incoming.camera_pose)
                .unwrap_or(Camera::ENGINE_START_POSE),
        );
        // A3 ≙ `game.camera_speed` (`sub_402CF0` @ `0x402CF0`). `Camera::CAMERA_SPEED_DEFAULT`
        // (`1.0`) is the original's STATIC initializer at `0x6F1008` and stays right as such -- but
        // the original overwrites it with the config value on the first level tick, behind the
        // `byte_6F11BA` one-shot latch, and never re-reads it. This port has no reason to defer the
        // read to a tick nobody can observe the difference from, so it applies it at load: same one
        // value, same "read once per process/level" shape.
        camera.set_camera_speed(system_config.float("game.camera_speed"));
        // W5b ≙ ленивое чтение `sub_4B12D0` (флаг `0x70E790`, аксессоры `sub_4B1770`/
        // `sub_4B17D0`/`sub_4B1830`): клип-плоскости — из `Scripts/camera.txt` (шипнутый файл:
        // near-person 0.1 / near-free 1.0 / far 600; кодовые дефолты 0.1/1.0/420). У оригинала
        // файл читается при первом обращении к плоскостям; порт применяет его при загрузке сцены —
        // тот же паттерн «прочитано один раз», что у `game.camera_speed` выше.
        camera.set_clip_planes(crate::level::camera::ClipPlanes::load(&assets));
        // Built from the SAME `assembly.prepared` about to move into `Self::prepared` below --
        // borrowed here, before the move, purely CPU work (`gameplay_trace_geometry`'s own doc:
        // no GPU device involved).
        let world_trace = gameplay_trace_geometry(&assembly.prepared);
        // L7-в: built here for the same reason and at the same moment -- CPU-only, from the same
        // `assembly.prepared`, before it moves into `Self::prepared`.
        let camera_trace = camera_clearance_geometry(&assembly.prepared);
        // The vision query's own trace -- same moment, same source, its own mask
        // (`vision_trace_geometry`'s doc). Дверные дроу из него уходят: их живую половину
        // несёт [`Self::door_vision`].
        let vision_world_trace = vision_trace_geometry(&assembly.prepared, &anim_skip_draws);
        eprintln!(
            "kdr level {level_name}: gameplay_trace_triangles={} vision_trace_triangles={} camera_trace_triangles={}",
            world_trace.triangle_count(),
            vision_world_trace.triangle_count(),
            camera_trace.triangle_count()
        );
        load_trace.level_leave(true).map_err(GameLoadError::Trace)?;
        // Read before `assets` is moved into the scene below.
        let strings = load_string_table(&assets);
        // E1: тем же порядком и по той же причине — читается до переезда `assets` в сцену.
        // Нечитаемый файл не отказ загрузки: без него каждая реплика покажет `No such phrase:`,
        // ровно как в оригинале с пустой таблицей.
        let phrases = crate::logic::locale::Locale::load(&assets).unwrap_or_else(|error| {
            eprintln!("kdr level {level_name}: no locale.txt, every line will be blank: {error}");
            crate::logic::locale::Locale::default()
        });
        // E4: тем же порядком. Нечитаемый файл — молчащая болтовня, не отказ загрузки.
        let random_phrases = crate::logic::random_phrases::RandomPhrases::load_or_empty(&assets);
        let (hud, in_game_screens, mut ui_resources, fonts, forms, cursor_table) =
            load_interface(&assets, &strings);
        // Каталог сейвов — до переезда `assets` в сцену (тот же
        // приём, что у строк ниже).
        let saves_dir = assets.base.join("saves");
        load_portraits(
            &assets,
            entities
                .walk(registry::ANY_KIND, registry::ANY_TEAM, registry::ANY_PLACE)
                .map(|(_, entry)| entry.payload().placement()),
            &mut ui_resources,
        );
        let mut scene = Self {
            assets,
            system_config: system_config.clone(),
            level_name: level_name.to_owned(),
            prepared: assembly.prepared,
            world_trace,
            vision_world_trace,
            door_vision,
            camera_trace,
            camera,
            pressed: PressedKeys::default(),
            captured: false,
            gpu: None,
            gpu_error: None,
            load_trace: load_trace.clone(),
            floor_visibility: FloorVisibility::default(),
            clock_seconds: 0.0,
            double_click: crate::level::double_click::DoubleClick::default(),
            gamma: video_config.gamma,
            campaign_phase: phase,
            // C4: nothing has asked for a level change on the frame a level is built.
            pending_level_change: None,
            // A level never opens with a story film already up; `movie()` raises it.
            movie: None,
            grid,
            sealed_grid,
            grid_diagnostic,
            squad,
            entities,
            // `R8`: реестр при сцене, в держатель не сдавался (протокол — [`super::entities`]).
            entities_lent_out: false,
            // `R5.6`: до первого хода игрока обходить нечего — пятёрка стоит на конце.
            player_turn_walk: registry::Cursor::end(),
            pending_stance_pools: Vec::new(),
            unit_inv,
            // Общего гейта тактических слоёв («сетки хексов») больше НЕТ — она
            // рисуется ВСЕГДА. [ДИЗ] у оригинала ни клавиши, ни выключателя: все 10 мест
            // записи флагов слоёв (`sub_547BB0`) — вход в уровень (`0x50E61B`, `0x50F5E4`),
            // выделение (`0x52700B..0x52C62B`) и `PathShowDrv` (`0x5C0208..0x5C0379`), ни
            // одного из ввода; `sub_522910` форсит `mark_exit_zone`/`mark_lands` в 1, а
            // `joint` включается при входе в уровень и не гасится ничему
            // (`docs/audit/recon-tactical-markers.md` §3, §6;
            // docs/audit/kdr95-grid-vs-visibility-zones.md §1, §4). Выдумка F8 (`KeyG`-тумблер
            // со стартом «выключен») и склейка KDR-89 (слой = L-hold, старт off — сетка
            // исчезла из игры, рапорт владельца) обе сняты.
            //
            // Полю ниже остаётся липкий бит конусной подсистемы (кнопка 9): на входе в
            // уровень клавиша L отпущена и кнопка не нажата ⇒ бит выключен ([ВЫВ]; конусов
            // у порта всё равно нет — поле только моделирует бит `GameForm+40`).
            visibility_zones_sticky: false,
            // `game.mark_path` / `game.mark_wave_front` -- the only two of the four the config can
            // actually silence.
            marks_path: system_config.flag("game.mark_path"),
            marks_wave_front: system_config.flag("game.mark_wave_front"),
            // OFF is what the original does (the field's own doc); the flag is what asks for more.
            path_preview: false,
            // ⛔ Seeded from the REGISTRY, deliberately not from `system_config` — and the two are
            // routinely different. This field is "what the registry last said", not "what this
            // level runs on"; `refresh_live_settings` writes a scene field only when the registry
            // MOVES away from this baseline.
            //
            // Seeding it from `system_config` instead would break every caller that loads a level
            // with an explicit config — which is every capture and every test: their config is not
            // the developer's `system.cfg`, so the first tick would see a difference that no player
            // made and quietly replace the pinned settings with whatever the profile holds.
            live_settings: LiveSettings::observed(),
            grid_overlay: None,
            grid_overlay_dirty: true,
            anchored_overlay: None,
            pick_body_scratch: Vec::new(),
            pick_object_scratch: Vec::new(),
            // See the field's own doc: the tactical cursor is what a tactical game starts in, and
            // free-look is the mode that has to be asked for.
            tactical_cursor: true,
            free_look_enabled: false,
            person_camera_return: None,
            // Starts `false` regardless of what a caller eventually wants: threading
            // `-possess-any` through this constructor would mean adding a parameter to all SEVEN
            // loader entry points between here and `Self::load`/`Self::load_debug` (none of which
            // otherwise need to know about M5.4 at all) for a value only [`Self::load_debug`]'s
            // own caller (`shell::app::route_scene`) ever actually has. [`Self::set_possess_any`]
            // is the same "construct plain, override after" seam
            // [`Self::set_clock_seconds`]/[`Self::set_gamma`] already established for exactly this
            // reason; [`Self::load_debug`] calls it once, right after construction, so every
            // caller that goes through that entry point still gets the flag applied before the
            // scene is ever rendered or clicked on.
            possess_any: false,
            selected: None,
            frame_size: (0, 0),
            ui_scale: 1,
            cursor_screen: None,
            lift_riders: Vec::new(),
            cursor_pick: None,
            cursor_pick_dirty: true,
            grid_world_extent: None,
            held_mouse_buttons: (false, false, false),
            cursor_delta: (0.0, 0.0),
            facing_pushes: BTreeSet::new(),
            mouse_sensitivity: system_config.float("system.input.sensitivity"),
            squad_introduced: false,
            selection_diagnostics: true,
            refused_selection_diagnostics: BTreeSet::new(),
            teammate_broadcast: Vec::new(),
            // `N1`: подписки на шину менеджера — кампания и `RespawnerDeadList`, оба слушают
            // «кто-то погиб». Заводятся здесь, а не в пути гибели: у оригинала наблюдатель
            // подписывается один раз, при рождении, а не при каждом событии.
            manager_bus: {
                let mut bus = observers::ObserverBus::new();
                bus.subscribe(
                    observers::ObserverId::CAMPAIGN_DEATHS,
                    observers::ManagerEvent::SOMEBODY_DIED,
                );
                bus.subscribe(
                    observers::ObserverId::RESPAWNER_DEAD_LIST,
                    observers::ManagerEvent::SOMEBODY_DIED,
                );
                // Третий приёмник смерти — опыт за убийство и штраф морали
                // (`sub_50F7F0`, обработчик типа `3` из `sub_5106A0`).
                bus.subscribe(
                    observers::ObserverId::SHARED_EXPERIENCE,
                    observers::ManagerEvent::SOMEBODY_DIED,
                );
                // Фракции-движок: четвёртый приёмник — `EnemyDetector` (`dword_710E5C`,
                // ctor `sub_573B50` подписан ключом `3`), слот 1 = `sub_575330`:
                // «убил члена фракции → вся фракция враг».
                bus.subscribe(
                    observers::ObserverId::ENEMY_DETECTOR,
                    observers::ManagerEvent::SOMEBODY_DIED,
                );
                bus
            },
            bus_log: std::collections::VecDeque::new(),
            trace: std::collections::VecDeque::new(),
            trace_tick: 0,
            god_teams: HashSet::new(),
            god_bodies: HashSet::new(),
            cheats_path: None,
            death_strategies_run: 0,
            death_notice_after_strategies: None,
            active_movements: Vec::new(),
            active_rotation: None,
            active_shot: None,
            pending_shot_action: None,
            active_throws: Vec::new(),
            grenade_physics: None,
            pending_throw_action: None,
            pending_hit_action: None,
            debug_last_blast: None,
            scatter_picks: 0,
            debug_last_flight: None,
            sweep_origin: BTreeMap::new(),
            turn_counter: 0,
            autoturn: false,
            just_stopped_movements: Vec::new(),
            walk_sighting_interrupts: BTreeMap::new(),
            move_point_interruptions: BTreeSet::new(),
            walk_reaction: None,
            // Пусто на каждую загрузку уровня — оригинал сбрасывает память
            // «видели» ровно там же (`sub_555550` из `sub_50E610`).
            ever_seen_hostiles: std::collections::HashSet::new(),
            // п.31 аудита: наблюдатели звука строятся на каждое тело заново (композит
            // `sub_57EBA0` живёт на сущности) — память пуста на каждую загрузку уровня.
            vis_voice_memory: std::collections::BTreeMap::new(),
            shoot_voice_state: std::collections::BTreeMap::new(),
            shot_arrivals_live: None,
            // Список значков пуст на каждую загрузку уровня — у оригинала его
            // чистит событие спавнера 4 (`sub_5705C0` → `sub_4646D0`), а восстанавливает
            // ctor формы из ключей матрицы (`sub_55DD70`), которые там же сброшены.
            enemy_icon_roster: Vec::new(),
            // W5c: список взломанной техники пуст на каждую загрузку уровня — у
            // оригинала его чистит то же событие спавнера 4 (`sub_570D30` → `sub_4646D0`),
            // а восстанавливает ТОЛЬКО сейв (`sub_56D630`); при новом уровне роботов
            // «игрока» нет (событие 3 шлёт только смена команды).
            hack_vehicle_roster: Vec::new(),
            turn_ring: Self::seat_registered_sides(),
            item_tables,
            item_sets,
            level_thresholds,
            prop_kinds,
            clip_caches,
            sound: sound::SoundBridge::default(),
            // Плеер музыки живёт пустым до `start_level_music` в хвосте загрузки —
            // там читаются Themes.txt, эпизод и `system.sound.themes`.
            music: crate::logic::music::MusicDirector::new(),
            squad_seen_danger: 0,
            squad_seen_hostiles: Vec::new(),
            squad_seen_danger_override: None,
            sound_schemes,
            logic_sounds,
            // Блок D: менеджер видит тот же глобальный множитель качества эффектов, что и
            // статические партикли уровня (`sub_49B820`, поле `+24`) -- взрыв на «низком качестве»
            // должен редеть ровно так же, как костёр на карте.
            effects: effects::EffectManager::new(video_config.effects_quality),
            // U8: разобранные источники звука карты. Пустой рантайм рядом с ними -- активация
            // уровня стоит НИЖЕ, в самом конце загрузки, ровно как шаг 4 `sub_402990`.
            sound_placements: document.sound_placements.clone(),
            sounds: LevelSounds::default(),
            effect_table,
            doors: level_doors,
            lift_cells,
            lifts,
            anim_parts,
            object_draws,
            debris: Vec::new(),
            shards: Vec::new(),
            object_traces: BTreeMap::new(),
            level_objects: objects::LevelObjects::from_document(&document),
            alignment: alignment_graph,
            panic_table,
            panic_player: panic::PanicPlayer::new(),
            // The player's own turn is the one the ring parks on first, and its mask is empty.
            camera_mask: hidden_movement::CameraMask::for_player_turn(),
            // Nothing is acting yet, so no `EntityTake` exists yet either.
            camera_take: None,
            hidden_movement_checkboxes,
            anispeed,
            last_progress_logged: -1.0,
            fonts,
            hud,
            ui_resources,
            screens: crate::logic::screens::Screens::new(),
            forms,
            // D3: no cutscene is running at level entry -- `dword_711688` is BSS, i.e. zero.
            scene_mode: crate::logic::script_scene::ScriptSceneMode::new(),
            scene_mode_size: (
                crate::logic::interface::BASE_WIDTH,
                crate::logic::interface::BASE_HEIGHT,
            ),
            // B3: nothing is open at level entry -- `sub_465160` builds the child lazily, on the
            // first `M`.
            options: None,
            // Nothing is built until the player first asks for the menu -- `sub_465160`'s own
            // "create if needed" laziness, not an optimisation.
            parked_options: None,
            // Игра идёт; флаг конца игры поднимает только акт (`wingame`/`loosegame`).
            game_ended: None,
            pending_shell_menu: None,
            question: None,
            resave_question: None,
            saves_dir,
            exit_question: None,
            recruit_question: None,
            dismiss_question: None,
            bring_question: None,
            in_game_screens,
            screen_page: 0,
            journal_theme: 0,
            journal_entry: 0,
            news_cursor: 0,
            // Дневник открывается в режиме показа — редактор прячет конструктор
            // (`sub_46F210`), и никто его не открывает сам.
            journal_editor: None,
            journal_editor_text: String::new(),
            journal_question: None,
            // Описания флагов не показаны; карта — localmap (`sub_46F5B0`
            // зажигает `localmap`, `this+124 = 1`), городская карта не разобрана.
            flag_desc: None,
            flag_desc_ok_pressed: false,
            navigation_mode: 0,
            navigation_episode: None,
            hot_line_key: String::new(),
            hot_line_table: None,
            armed_screen_button: None,
            inventory_slot_table: None,
            held_item: None,
            // Блок A: память пуста до первого открытия экрана -- ровно то состояние, которое
            // `SlotStrategy::Fill` оставляет после себя.
            inventory_cells: crate::logic::slot_view::CellMemory::new(),
            // D21/P5: свежий leveluper без прибавок -- `sub_58AA00` обнуляет `this+12..+40`.
            leveluper_temps: [0; crate::logic::levelup::TRAIT_COUNT],
            trade_cells: crate::logic::slot_view::CellMemory::new(),
            icon_interest: crate::logic::slot_view::IconInterest::new(),
            purse: incoming
                .as_ref()
                .and_then(|incoming| incoming.purse)
                .unwrap_or_else(crate::logic::trade::Purse::new),
            trade_slot_table: None,
            trader_table: None,
            trade_counter: Vec::new(),
            trade_selected: 0,
            // Блок C: до первого клика по торговцу партнёра нет вовсе -- и это не «пустое
            // значение по умолчанию», а состояние «экран торговли открывать не с кем».
            trade_with: None,
            trade_pending: None,
            talk_hold: false,
            pending_use: None,
            pending_hack: None,
            pending_shipment: None,
            respawn_crew: Vec::new(),
            script_kill_queue: Vec::new(),
            pending_object_use: None,
            // Полки трупа и подхода к нему до первого клика нет — то же
            // состояние «окно открывать не о чем», что у `trade_with` выше.
            pending_corpse_use: None,
            corpse_shelf: None,
            storebox: None,
            storebox_open: false,
            script_move_tickets: BTreeMap::new(),
            next_script_move_ticket: 1,
            strings,
            phrases,
            // E1: до первого `say` окна нет, и это не «пустое значение по умолчанию», а
            // состояние «очередь актов идёт своим ходом».
            say_window: None,
            random_phrases,
            say_screen_before: crate::logic::screens::GameScreenState::None,
            messages: Vec::new(),
            message_scroll: 0,
            // Конструктор `sub_463200` оставляет ленту утопленной (`f24 = f22`) —
            // поднятие на пол-окна делает первый же пост уровня (`sub_56E350`).
            message_extent: MessageExtent::Hidden,
            message_extent_anim: 0.0,
            message_arrow_hover: None,
            journal_stamp: 0,
            journal_poll_due: 0.0,
            handbook: incoming
                .as_ref()
                .and_then(|incoming| incoming.handbook.clone())
                .unwrap_or_else(crate::logic::handbook::Handbook::new),
            database_page: 0,
            database_cursor: [(0, 0); 4],
            handbook_catalog: None,
            handbook_stamp: 0,
            handbook_seen: 0,
            database_banner: None,
            // Реестр карт на входе в уровень — ветка `sub_52C870` на каждом
            // `UsualLevelEnter`: приехавший список дополнить текущим именем, новое имя
            // взводит «есть новая карта». Первая загрузка (без `Incoming`) — пустой список
            // и взведённый флаг, как новая игра оригинала.
            visited_levels: {
                let (mut levels, _) = incoming
                    .as_ref()
                    .and_then(|incoming| incoming.maps.clone())
                    .unwrap_or_default();
                if levels.iter().all(|name| name != level_name) {
                    levels.push(level_name.to_owned());
                }
                levels
            },
            navigation_dirty: {
                let (levels, mut dirty) = incoming
                    .as_ref()
                    .and_then(|incoming| incoming.maps.clone())
                    .unwrap_or_default();
                if levels.iter().all(|name| name != level_name) {
                    dirty = true;
                }
                dirty
            },
            database_activated: false,
            navigation_map: None,
            navigation_flags: Vec::new(),
            navigation_flag_rows: None,
            // Тот самый генератор, что уже отработал расстановку выше —
            // один поток на весь запуск, а не второй объект со своим зерном.
            rng: engine_rng,
            // (wording updated 2026-09-04, KDR-73 recon): recomputed from the POPULATION by
            // `resync_combat_mode_silently` immediately below (then again by `refresh_combat_mode`
            // on the first turn pump), before anything can read it -- `sub_5C3240`'s own ctor
            // likewise starts the singleton IN combat (`+16 = 1`) and lets the first recompute
            // settle it. There is NO vision term in the predicate: `sub_5C38F0` asks "any LIVE
            // hostile in the registry". "Enemy AND seen by the squad" is a DIFFERENT source -- the
            // HUD icon list (`sub_56C300`/`sub_56EF20`, an event-driven list over the
            // `PlayerTeamSpectator` vismap), not this flag.
            combat_mode: true,
            combat_mode_override: None,
            last_shot_from_rear: None,
            world_drops: crate::logic::death::WorldDrops::new(),
            // Ни одного лежащего предмета при загрузке -- ни видов, ни бросков.
            scattered_looks: BTreeMap::new(),
            scattered_kinds: BTreeMap::new(),
            // `R4b`: на свежей карте трупов нет. Дом живёт ровно одну карту, как и сама сцена.
            corpses: crate::logic::death::Corpses::new(),
            // M8 block 8: the mode bit starts DOWN -- `GameForm`'s own `+40` is zeroed by its
            // constructor and only the key raises it.
            hack_mode: false,
            // M8 block 5: nothing is held before the first key event, which is also what
            // `byte_70DC88` holds after DirectInput's own zeroing.
            held_keys: cursor_manager::HeldKeys::default(),
            cursor_table,
            // See the field's own doc: `NullCursorMgr`'s click is `nullsub_1`.
            cursor_manager: CursorManager::Null,
        };
        // The driver's own sentinel frame -- `current == 7` starts slot 0's turn and ticks
        // nobody (`crate::logic::turn_ring`'s module doc). In the original this is simply the first
        // frame after level entry; here it is pumped once during load so that a body's movement
        // points are restored before any caller can read them, and `GpuScene::tick` carries every
        // frame after it.
        // The roster, printed once, before any turn runs. Without it a live log names bodies
        // by index and nothing says who that index IS or where it started -- which made "what
        // happened on the map" unanswerable after the fact.
        scene.log_population_roster();
        // §A6(п.19): разрушенное в прошлый заход восстанавливается ДО первого хода —
        // флаги/меши/рёбра/мемо, чтобы ни расстановка, ни первая команда PassField не видели
        // воскресшую мебель (класс `sub_436BF0` оригинала применяет секции `levels.dat`
        // при входе).
        scene.restore_destroyed_objects();
        // C4 (contract §4): `alignment.txt` has just been parsed from scratch by
        // `load_population`; whatever `alignment(a,b,rel)` the campaign ran on any earlier map goes
        // back on top of it, in the order it was written. Above every consumer of the table -- the
        // combat-mode recompute below is the first one, and it asks who is whose enemy.
        scene.replay_alignment_overrides();
        // A5: the campaign learns which level this is, and who is in the squad. This is what
        // `context(h_house,0) & hero(player)` is waiting for, and it stands HERE -- above
        // `pump_turn_ring` -- for one reason: that call runs the driver's sentinel frame, which
        // begins the player's first turn and therefore emits the campaign's first `on_start_turn`.
        // A signal is an impulse, so a trigger written `context(X) & on_start_turn : …` sees that
        // very first turn only if the context is already announced when it arrives. Below the pump,
        // every such trigger would silently lose its first turn on every level in the game.
        scene.announce_level_to_campaign();
        // `sub_5C2A50`'s own order, and the reason `sub_5C3AC0` exists at all: the game logic is
        // reset QUIETLY first (`sub_5C2970` -> `sub_5C3AC0`, no MP handout, no event), and only
        // then does the level get built and the loud recompute (`sub_5C3D60(1)`) run over it. Here
        // that is `resync_combat_mode_silently` followed by `pump_turn_ring`'s own
        // `refresh_combat_mode` -- without the silent one the ctor's `combat_mode: true` would
        // read as a CHANGE on any level whose population is not hostile (`command`, `factory`,
        // `suburbia` in the shipped corpus), and the port would hand out a full turn's MP on the
        // way in. See `docs/audit/recon-combat-mode-k1-k3.md` §3.
        scene.resync_combat_mode_silently();
        scene.pump_turn_ring();
        scene.select_on_level_entry();
        // `R7`, узел 1 из шести: `[ДИЗ 0x50C87C]` — ПОСЛЕДНИЙ содержательный шаг загрузки
        // уровня, прямо перед установкой полосы в 100 %:
        //
        // ```text
        // 0x50c87c  call 0x510000    ; боевая стойка всем людям сторон 2 и 4
        // 0x50c881  call 0x50dbc0    ; очки хода всем записям
        // 0x50c886  push 0 / push 3 / call 0x50f780   ; событие 3 каждой записи
        // 0x50c8b6  mov dword [esp], 0x3f800000       ; полоса = 100 %
        // ```
        //
        // Порядок здесь тот же.
        scene.recompute_alert_stances();
        scene.refill_every_bodys_move_points();
        scene.broadcast_level_loaded();
        // Тема карты стартует в момент входа на уровень (`sub_50E370`, событие 1)
        // — после расстановки и пересчёта боевого режима, рядом с активацией источников
        // звука карты: тот же смысл «старт звука уровня».
        scene.start_level_music();
        // **U8** ≙ шаг 4 «Старта уровня» `sub_402990`: слот 8 мира -> `PoLGameLevel` слот 4 =
        // `sub_420A50`. Он стоит ПОСЛЕ всей загрузки, и здесь тоже: активация тратит жребии
        // общего `rand()` (выбор имени зацикленному, разброс старта каждому), а до неё их тратит
        // расстановка. Поменять порядок -- сдвинуть расстановку.
        scene.activate_level_sounds();
        Ok(scene)
    }
}
