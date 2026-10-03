//! Загрузка уровня: конструкторы `GameScene` и главный конструктор `load_from_bytes_with_trace_and_phase_and_incoming`.

use crate::level::assets::LevelAssets;
use crate::level::assets::LightmapAtlasTexture;
use crate::level::scene::*;

impl GameScene {
    /// Читает и проверяет стартовый уровень, выбранный данными, без запасной карты-выдумки.
    pub fn start_level(assets: &Assets) -> Result<String, AssetError> {
        assets.start_level()
    }

    /// Загружает документ уровня и подготовку к рендеру без wgpu-устройства; население — как без `-phase` ([`Self::load_with_phase`]).
    pub fn load(assets: Rc<Assets>, level_name: &str) -> Result<Self, GameLoadError> {
        Self::load_with_phase(assets, level_name, None)
    }

    /// [`Self::load`] плюс фаза кампании для населения (`crate::core::cli::LaunchOptions::phase`); `None` — фаза `0` ([`load_population`]).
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

    /// CPU-данные сцены из переданных байтов уровня: шейдеры и текстуры по-прежнему через `assets` (корпусные вызовы проверяют конкретный смонтированный файл без повторного чтения). Население — как без `-phase`.
    pub fn load_from_bytes(
        assets: Rc<Assets>,
        level_name: &str,
        level_bytes: &[u8],
    ) -> Result<Self, GameLoadError> {
        Self::load_from_bytes_with_phase(assets, level_name, level_bytes, None)
    }

    /// [`Self::load_from_bytes`] плюс переопределение фазы ([`Self::load_with_phase`]).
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

    /// CPU-данные сцены, с записью фаз прогресса оригинала в точках, которых достигает загрузчик (отложенные секции завершаются сразу). Население — как без `-phase`.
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

    /// [`Self::load_from_bytes_with_trace`] плюс фаза единственного прохода спавна [`load_population`] — `dword_70FD68` оригинала; `None` — фаза `0`, которую `sub_54DD60` пишет в глобал при входе в новый эпизод.
    /// Отряд сюда не приносится: [`World::squad`] формируется из спавн-таблицы ЭТОГО уровня; [`Incoming`] строит только [`Self::go_through_exit`] через приватный [`Self::load_from_bytes_with_trace_and_phase_and_incoming`].
    /// Своих настроек не несёт (в отличие от [`Self::load_debug`], входа живой игры): поля, зависящие от реестра, разрешаются по [`SystemConfig::default`] (зарегистрированные дефолты `sub_4908A0`, как свежая установка без `system.cfg`).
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

    /// Читает байты `level_name` из `assets` и грузит как назначение настоящего перехода (`Self::go_through_exit`, ветка `ExitOutcome::Arrives`): единственный вызывающий, строящий [`Incoming`], а значит единственный путь,
    /// где [`World::squad`] переезжает без изменений. `system_config` — всегда [`LevelData::system_config`] СТАРОЙ сцены: переход посреди сессии использует настройки, с которыми она стартовала, а не перечитывает `system.cfg`.
    /// `progress` — приёмник загрузочной полосы; на этом пути он живой: `on_event` отдаёт [`Self::go_through_exit`] свой `SceneCtx::present`, тот заворачивает вызов в [`crate::shell::loading_screen::with_loading_screen`], переход показывает тот же экран, что запуск.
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
            // Уровень, в который вошли через выход, `-give` не несёт: флаг — инструмент времени загрузки, не состояние кампании.
            None,
            system_config,
            progress,
        )
    }

    /// Настоящее тело [`Self::load_from_bytes_with_trace_and_phase`] плюс перенос отряда (остальные
    /// загрузчики — `None`; `Some` только [`Self::load_arriving`]); `give` — `None` кроме
    /// [`Self::load_debug`] ([`DebugOptions::give`]). `system_config` — настройки, по которым
    /// загрузка разрешает поля, зависящие от реестра (лайтмапы, скрытое движение, `anispeed`,
    /// `game.type`, `game.environment`, скорость камеры, флаги меток); передаётся вызывающим: игра
    /// читает `system.cfg` один раз ([`LevelData::system_config`], `crate::shell::app::run`), у
    /// тестов — [`SystemConfig::default`] (`sub_4908A0`). `progress` — загрузочная полоса
    /// ([`LoadProgressSink`], числа `Scripts/loadprogress.txt` — [`super::load_progress`]).
    /// # ⚠️ Порядок эмиссий НЕ совпадает с порядком оригинала
    /// Оригинал (`sub_41EF70`, [`super::trace::LEVEL_LOAD_STAGES`]): `level → geom → pass → obj →
    /// lght → eff → sound → end`; порт: `level → geom → obj → lght → end → eff → pass → sound`
    /// (`.grid` читается ПОСЛЕ эффектов, `assemble_static_level` идёт сразу за лайтмапом). Фазы
    /// посажены на шаги по смыслу; перестановка загрузчика ради отчёта была бы правкой поведения.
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
        // Шаг «шейдеры»: набор карты, `effects.shader`, `units.shader`. У оригинала в статусе голое имя уровня без суффикса (`str_res` = `%s`).
        enter_load_stage(load_trace, progress, LoadStage::Level)?;
        let document =
            LevelDocument::parse(level_name, level_bytes).map_err(GameLoadError::Document)?;
        let mut diagnostics = BTreeSet::new();
        let shader = load_level_shader_or_fallback(&assets, level_name, &mut diagnostics)?;
        // Шаг «геометрия»: разбор `general/basis` в отрисовываемые куски.
        enter_load_stage(load_trace, progress, LoadStage::Geometry)?;
        // Рендер идёт из `general/basis` — потока, который рисует сам оригинал; репозитории полов MASCEV04 — запасной путь для документа без такой секции. Они декодируются в любом случае: питают трассировку и корпусную проверку.
        let (geometry_source, pieces, bounds) = match document.basis.as_ref() {
            Some(basis) => {
                // `general/basis` заменяет репозитории полов, но НЕ размещённые объекты: оригинал грузит их отдельной секцией (шаг 13) поверх геометрии мира.
                // Шаг «объекты» объявляется здесь, не до `match`: в этой ветке расстановка объектов — отдельный вызов, и фаза стоит ровно перед ним.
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
                // У размещённых объектов нет метки этажа `general/basis`: им явный `Unassigned`, видимы при любом переключателе этажей.
                // Куски анимируемой детали метятся (сборка вернёт индексы дроу и локальные матрицы для выборки дорожки); метятся ВСЕ размещённые куски (дорожки `None` у статичных): сборке нужен дроу каждого размещения, чтобы разрушение нашло геометрию.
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
                // Фолбэк без `general/basis`: одна функция строит и пол, и объекты, на два шага не разнести. Фаза «объекты» эмитится РОВНО ОДИН раз на любом пути — иначе трасса недосчиталась бы стадии, а полоса замерла бы на левом краю геометрии.
                enter_load_stage(load_trace, progress, LoadStage::Objects)?;
                let renders = project_static_and_placed_meshes(&document);
                let bounds = renders.iter().fold(Obb3::empty(), |bounds, placed| {
                    obb_union(&bounds, &placed.render.bounds)
                });
                // Фолбэк не классифицирует этажи (`project_basis_geometry`): геометрия `Unassigned`, видима при любом `FloorVisibility`. Метки анимируемых деталей — как в главной ветке; метится КАЖДЫЙ размещённый кусок.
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
        // `system.video.lightmaps` (default 1, sub_4908A0) гейтит атлас как у оригинала; выключен или карта без атласа — конвейер только с базой. `system_config` — параметр, не чтение с диска.
        let video_config = system_config.video();
        let lightmaps_enabled = video_config.lightmaps;
        // ≙ `sub_50DC20`: слово галочек, из которого строится маска хода компьютера, читается из реестра настроек; все десять по умолчанию `1`.
        let hidden_movement_checkboxes = hidden_movement::checkboxes(|key| system_config.flag(key));
        // ≙ `game.world.anispeed` (`0x441FE4`, ctor каждого `Person`/`Vehicle`): читается ОДИН раз и отдаётся обеим половинам (`GameScene::anispeed`).
        let anispeed = system_config.float("game.anispeed");
        let lightmap_summary;
        let mut halo_summary = "none".to_owned();
        let mut particle_summary = "none".to_owned();
        let mut character_summary = "none".to_owned();
        let mut shadow_summary = "none".to_owned();
        // Шаг «освещение» — УСЛОВНЫЙ, под тем же ключом, что атлас: у оригинала весь блок лайтмапов под `if (sub_48F550("system.video.lightmaps"))`, при выключенных фаза `ld_loadlevellght` не эмитится вовсе (полоса с `0.27` сразу на `0.4`, спека §1.3).
        // Гейт — тот же `lightmaps_enabled`, что у `match` ниже, и не зависит от наличия атласа: карта без лайтмапа у оригинала фазу проходит, грузить нечего.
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
        // Шаг «кэширование...» (`ld_loadlevelend`) — сборка статического уровня: куски, материалы и текстуры сводятся в один `PreparedLevel`. У оригинала последняя фаза первой половины, у порта здесь; порядок не переставлен (см. док функции).
        enter_load_stage(load_trace, progress, LoadStage::Cache)?;
        let mut assembly = assemble_static_level(&assets, pieces, bounds, &shader, lightmap)?;
        // Детали уровня с непустой дорожкой ключей — визуальная половина дверей. Индексы дроу даёт сборка ([`StaticAssembly::anim_draws`]), имя и дорожки — размещение.
        // Порт-локальный список: у оригинала дорожка внутри каждого `DynObject` (`+2168`), у порта детали сцены и логика дверей разделены, вектор — их стык.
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
        // Индексы дроу КАЖДОГО размещения (не только анимируемого): сцена держит их ради разрушения — скрыть объект = опустошить геометрию его дроу в слепке.
        let object_draws = std::mem::take(&mut assembly.object_draws);
        // Грани анимируемых деталей в СЫРОМ кадре меша, по одному [`WorldTrace`] на дроу (параллельно [`AnimatedPart::draws`]). Запрос видимости переводит сегмент обратной матрицей `выборка дорожки × локальная`:
        // как у оригинала ([ДИЗ sub_427D40]: сегмент × обратной +611, грани в сыром кадре, sub_4B29D0), открытая створка перестаёт резать луч, физически уехав из проёма.
        // Дроу деталей уходят из СТАТИЧНОГО vision-трейса ([`vision_trace_geometry`]): октодерево оригинала дверей не содержит.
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
        // Небо: обычная шестигранная геометрия, ссылка по уровню — колонка `Longshot` `Scripts/levels.txt` (recon `MULTIPASS-AND-SKY.md` Q4). Любое отсутствие/негодность ссылки терпится (`load_skybox` ошибок не возвращает): добавляется лишь диагностика.
        // ≙ `game.environment` (`0x413AA3`): шесть граней синтезируются движком и присутствуют всегда, гейт ТОЛЬКО этот ключ (`neg/sbb/and 6` кладёт в `LongShot+2004` `6` или `0`): весь куб или ничего. Дефолт `1`;
        // выключенный ключ пропускает `load_skybox` целиком — «ноль граней» порта.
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
        // Спрайты ореолов (`recon/HALO-EFFECTS.md`) и системы частиц (`level/particles.rs`) — из одних и тех же размещений `general/floors/*/effect/*`. Любой сбой терпится и сообщается: уровень без таблицы эффектов или материала спрайта рисуется как раньше.
        // ⛔ Шаг «эффекты» — тот, чей диапазон в оригинале ЧУЖОЙ: `[ДИЗ 0x41FB3F]` читает пару кэша `(0.4, 0.5)` вместо своей `(0.37, 0.385)`: полоса прыгает вперёд, на следующем шаге едет назад. Воспроизводится в `LoadStage::range_index`.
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
        // Материалы под боевые эффекты — безусловно, как сетка ниже: карта без партиклей всё равно должна показать взрыв.
        if !effects.event_particle_materials.is_empty() {
            assembly.prepared = assembly
                .prepared
                .with_event_particle_materials(effects.event_particle_materials)
                .map_err(GameLoadError::Prepare)?;
        }
        // Четыре материала тактического оверлея гексов — содержимое движка, разрешается безусловно (не зависит от размещений `general/floors/*/effect/*`, как ореолы/частицы выше).
        assembly.prepared = assembly
            .prepared
            .with_grid_materials(load_grid_materials(&assets, &mut diagnostics))
            .map_err(GameLoadError::Prepare)?;
        // Всё население уровня. `grid` остаётся на `Self` для `-entry N` (`Self::aim_camera_at_entry`), без повторного разбора `.grid`. Любая причина пустого населения (нет сетки, нет спавн-таблицы, провал skin/species/clip тела)
        // терпится самой `load_population` (диагностика, не провал), как у `load_effects`.
        // Шаг «проходимость»: `models/<карта>.grid` — сетка, ради которой у оригинала фаза `ld_loadlevelpass`; у оригинала она третья, у порта предпоследняя.
        enter_load_stage(load_trace, progress, LoadStage::Pass)?;
        let (grid, grid_diagnostic) = load_grid(&assets, level_name);
        if let Some(reason) = &grid_diagnostic {
            diagnostics.insert(format!("no population: {reason}"));
        }
        // Запечатывается один раз здесь, рядом с сырым разбором — не пересоздавать на каждый вызов `grid_overlay_layers` (`GameScene::sealed_grid`).
        let mut sealed_grid = grid.clone().map(SealedGrid::seal);
        // Реестр проходимости строится РАСШИРЕННЫМ допуском: нефлагированные `ManObjName`-следы
        // мебели (не лифт, след ≤ [`crate::logic::doors::WIDENED_MAX_CELLS`], без флагированной
        // части имени на карте — 4-хвост; следы двойных имён рвали живые проходы) запечатываются на
        // загрузке и освобождаются использованием/разрушением (оригинал их не admit-ит, мебель
        // проходима — «сквозь помойные баки», «Лорис сквозь коробки» — дыра данных, не движка).
        // РАЗМЕЩЕНИЯ-ДВЕРИ расширением НЕ запечатываются: нефлагированный след двери — открытый
        // ПРОЁМ (реестр `sub_532750` берёт только флаг): `edoor` h_house (2026/1949/1952
        // недостижимы из 1954), `door01` command (347/348 из 139), `doorlast` command, `Door_08`
        // suburbia. Предикат — [`objects::LevelObject::is_door`] (дверной `use` или «door» в
        // меше/имени); флагированные двери — рукой оригинала.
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
        // Строится по ЗАПЕЧАТАННОЙ сетке: в неё пишут рёбра двери.
        let mut level_doors = sealed_grid
            .as_ref()
            .map_or_else(doors::Doors::default, |sealed| {
                doors::Doors::from_grid_admitting_excluding(sealed, &door_placements)
            });
        // Баг владельца #6b: проход алиасинга — каждое `use`-размещение получает в реестре ПСЕВДОНИМ своего имени на существующие клетки (след AABB ∩ реестр; `depot01a` → клетка решётки `griddoor`).
        // Корпус и запечатка не меняются (алиас, не новый допуск); клип даёт проход `max_clip_seconds` ниже (детали размещения с тем же `Name`).
        if let Some(sealed) = sealed_grid.as_ref() {
            alias_placement_names(&mut level_doors, sealed, &document.object_placements);
        }
        // Хвост `sub_436100`: каждый клеткоблокирующий объект запечатывает свои клетки при построении сущностей уровня, поверх авторских цен `.grid` И запечатки загрузчика.
        // Здесь, до первого `PassField::compute`: поставочные сетки эти клетки закрытыми НЕ пишут (6398 из 7251 разбираются полностью проходимыми), отряды ходили сквозь закрытые двери, дроны вставали под мусорные баки.
        if let Some(sealed) = sealed_grid.as_mut() {
            level_doors.seal_all(sealed.door_edges_mut());
        }
        // Длительности клипов дверей — из дорожек ключей записей объектов ([ДАН]). Детали одной двери — placements с одним `Name`; оригинал берёт максимум по деталям (`sub_426740`, `cmovbe` в цикле) — `max_clip_seconds` то же.
        // Лифты — тот же проход даёт живые фазы ([`doors::Door`] как носитель арифметики) и клипы; клетки собирает [`doors::LiftCells::from_grid`].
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
            // ⛔ Начальную перестановку (ctor `sub_437550` зовёт `sub_437A10` раз при создании) порт НЕ повторяет: нужен индекс ЭТАЖА (`owner+108+2436`), которым авторская карта задаёт начальное положение лифта, он не разведан.
            // Рёбра переписываются первым юзом (правило 0.6, надбавка от авторских высот). ОТСТУПЛЕНИЕ: начальное состояние лифта.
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
        // Баг владельца #4: при входе восстанавливается ТОЛЬКО мемо «уже употреблено» дерева 1 `level_objects_data` (`sub_57A760`, клик-путь `sub_56FE80`): на нём коротит гейт употребления (`sub_57A7F0`).
        // ОТКРЫТОСТЬ НЕ ВОССТАНАВЛИВАЕТСЯ: байт фазы двери читал бы `sub_524280` → `Entity::SetOpen`, но чтение скользящей секции `levels.dat` на обычных перезаходах МИМО, и клик-открытая дверь запирается каждый заход **[ВЕЩ]**
        // (дверь к Сам-Ли). «Навсегда открытой» дверь делают только триггеры `_doors.act`. Стоит ПОСЛЕ `seal_all` (запечатка остаётся) и ПОСЛЕ `max_clip_seconds`; память здесь НЕ пишется — только метки живого реестра.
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
        // Отряд сцены: тот же, что передан (не переформируется, `GameScene::squad`), либо пустой, когда нет сетки, по которой формировать/сажать (уровень с негодной сеткой не теряет отряда, но и не несёт его дальше).
        let mut squad = Squad::default();
        // `None` без сетки (ничего не расставлено, переоценивать нечего) и при незагрузившемся `unit_inv.txt` (`GameScene::unit_inv`).
        let mut unit_inv = None;
        // Пусто без сетки: тела, которому держать предмет, тоже нет.
        let mut item_tables = ItemTables::default();
        // Кеш клипов прохода (наполняется внутри `if let Some(population)` ниже).
        let mut clip_caches = ClipCaches::default();
        // `item_sets.txt` этого захода — хозяин хранилищ контейнеров и resolver имён наборов для bring-ската живьём.
        let mut item_sets = ItemSets::default();
        // Пороги уровней; настоящий читается вместе с населением ниже, деградация — единственный порог 0 (у всех уровень 0, повышение не приходит).
        let mut level_thresholds =
            crate::logic::experience::LevelThresholds::parse(b"0").expect("порог 0 читается");
        // Так же: без тел `hold_model` никто не загружал.
        let mut prop_kinds: BTreeMap<String, usize> = BTreeMap::new();
        // Так же: без сетки нет тела с фракцией или моралью.
        let mut alignment_graph = alignment::Alignment::default();
        let mut panic_table = panic::PanicTable::default();
        // Общий список сущностей уровня; пуст без сетки (тел нет). Он единственный хозяин тел — нагрузка записи есть тело ([`Body`]).
        // АРЕНДОВАН у держателя ([`super::entities`]: протокол и `[ДИЗ 0x516550]` там): на переходе аренда возвращает реестр уходящей карты с телами отряда и их номерами, на чистом запуске — новый пустой.
        // Сносы захода — ниже, перед расстановкой ([`level_enter_sweep`]).
        let mut entities: registry::Registry<Body> = crate::level::scene::entities::lease();
        // В отличие от таблиц выше, к сетке не относится: `sub_448F40` читает её при первом использовании, не на уровень, а уровень без тел остаётся слышимым миром. CP1251 в ячейках описания в ключ поиска не попадает (все имена схем и событий — ASCII).
        // Шаг «звуки»: звуковые схемы уровня и источники звука самой карты (`U8`).
        enter_load_stage(load_trace, progress, LoadStage::Sounds)?;
        // Запись узла `sound`, которую порт не прочитал, — ТИШИНА там, где у оригинала звук; показывать счётчик в сводке загрузки, как у брата-эффекта (`load_effects`). `[ДАН]` на всех 32 поставочных картах ноль.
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
        // Cue-таблица UI-звуков ≙ ленивая инициализация `SndPlayerImp` (флаг `dword_70FEE8` + читатель `sub_557790` при первом `sub_558BF0`). Нечитаемый файл — деградация, как у схем выше: тишина пяти точек, не падение.
        let logic_sounds = match crate::logic::logic_sounds::LogicSounds::load(&assets) {
            Ok(sounds) => sounds,
            Err(error) => {
                diagnostics.insert(format!("logic sounds: {error}"));
                crate::logic::logic_sounds::LogicSounds::default()
            }
        };
        // `load_effects` разбирает тот же файл, но лишь когда карта ставит статичный эффект, и отбрасывает таблицу. Звуки ударов и взрывов называют системы, которых не упоминает ни одно размещение (`hit_small_sparks`, `model_destruct`, …),
        // поэтому таблица живёт дольше загрузки и есть на картах без размещённых эффектов.
        let effect_table = match assets.effects_table_text() {
            Ok(text) => EffectTable::parse(&text),
            Err(error) => {
                diagnostics.insert(format!("no effect sounds: {error}"));
                EffectTable::default()
            }
        };
        // Часть слота 11 спавнера `sub_54DD60`, ДО расстановки: ФАЗА кампании выбирает строки
        // спавн-таблицы. `Campaign::enter_level` читает строку `levels.txt`: эпизод, восемь
        // выходов, стоит ли фаза или обнуляется (живёт в пределах эпизода). `-phase` — отладочное
        // переопределение ПОСЛЕ `enter_level` (иначе смена эпизода стёрла бы фазу);
        // `GameScene::campaign_phase` хранит ФЛАГ, не значение (`debug_flags.rs`). Смена ЭПИЗОДА
        // нужна стирке `levels.dat` (`sub_5106E0` пересоздаёт файл пустым), но НЕ памяти счётчиков:
        // чистил бы их `sub_579DA0` (событие 4), а он СПИТ **[ВЕЩ]** (записи трёх карт одной партии
        // вперемешку, `lor` жив после `phase(1)`); счётчики вечны в пределах партии
        // ([`crate::logic::kills`]).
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
        // ОДИН генератор на весь запуск, как два слова в `.data` оригинала: на первой карте — здесь
        // (целочисленный поток от часов, вещественный от единицы, `Lehmer::at_process_start`,
        // `crate::logic::rng`), дальше едет с отрядом и камерой (`Incoming::rng`). ⛔ Зерно из хеша
        // ИМЕНИ УРОВНЯ (`level_population_seed`) — выдумка порта: одна раскладка каждый запуск (оба
        // бронеавтобуса вступления `h_house` в одном углу зоны); у движка клетку выбирает поток,
        // посеянный `time64(NULL)`.
        let mut engine_rng = incoming
            .as_ref()
            .and_then(|value| value.rng)
            .unwrap_or_else(Lehmer::at_wall_clock);
        // Сносы захода — `[ДИЗ 0x54E267]` (событие 1, `UsualLevelEnter` `sub_5107C0`) ДО
        // расстановки `[ДИЗ 0x54E294]` ([`level_enter_sweep`]); новая игра (`incoming == None`) и
        // карта без сетки — полная стёрка. Стёрка и расстановка идут через живой синглтон убитых
        // [`crate::logic::kills`]: стёрка опустошает его ДО расстановки, расстановка читает и
        // ДОПОЛНЯЕТ (find-or-create). Два ПОСЛЕДОВАТЕЛЬНЫХ захвата: один на оба блока нельзя
        // (внутри `?`, живое заимствование из RefCell не вынести). Финальный тик первой половины —
        // правый край кэша (0.5), дальше вторая половина.
        progress(ProgressTick::Stage(LoadStage::Cache, 1.0));
        // U7: первая эмиссия второй половины — `Begin` (0.0 → 0.50). Оригинал начинает вторую половину конструктором `UsualLogicFrame` (`sub_50C4C0`, `[ДИЗ 0x50C5CE]`), сразу после первой.
        progress(ProgressTick::Logic(LogicStage::Begin, 0.0));
        // U7: «сколько уже живёт» — [ДИЗ sub_510530/sub_50DD10]: проход реестра `(0x700, 0xFF, 0x3B0000)`, снятый ДО сноса захода (emit 4 на `0x54E25B` раньше emit 1 `UsualLevelEnter`, `0x54E274`, в `sub_54DD60`).
        // При переходе в счёт входят все тела ПРЕДЫДУЩЕЙ карты, которых заход вот-вот сотрёт — так у оригинала, поэтому пересаженные единицы двигают полосу.
        let living_at_spawn_start = i32::try_from(
            entities
                .walk(registry::ANY_KIND, registry::ANY_TEAM, registry::ANY_PLACE)
                .count(),
        )
        .unwrap_or(i32::MAX);
        crate::logic::kills::with(|kills| {
            // Место события 4 (`sub_579DA0`): у живого оригинала здесь чистился бы список и перечитывалось поколение, но обработчик СПИТ [ВЕЩ], `begin_level` у порта no-op (счётчики вечны в партии). Дверь — до стёрки и расстановки (шина оригинала шла здесь).
            kills.begin_level(effective_phase, episode_changed);
            level_enter_sweep(&mut entities, incoming.is_some() && grid.is_some(), kills);
        });
        // Дисковая половина `saves\levels.dat`: чтение при входе раньше всего (применяется только к нетронутым синглтонам свежего процесса, [`crate::logic::levels_dat`]); стирание — на новой игре и смене эпизода (`sub_5106E0`); запись — на УХОДЕ с карты.
        crate::logic::levels_dat::restore_if_fresh();
        // Стирание ПОСЛЕ чтения: стёрка новой игры должна увидеть файл, чтобы стереть и его (оригинал пересоздаёт levels.dat пустым той же дверью события 1).
        if !incoming.is_some() || episode_changed {
            crate::logic::levels_dat::erase();
        }
        // Баг #4: вход НЕ трогает множество «уже употреблено» (дерево 1 чистит только новая игра, `sub_579D50`); смена эпизода пересоздаёт пустым ФАЙЛ `levels.dat` (`sub_5106E0`), не память. `begin_level` — no-op, шов отмечает место шины.
        crate::logic::door_memory::begin_level(episode_changed);
        // Память разрушений входом не трогается (чистит только новая игра) — та же шина, что у памяти дверей.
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
                    // Слот 11 спавнера: загрузка уровня; скриптовый проход (слот 12) — позже, из `GameScene::script_spawn`.
                    None,
                    &mut engine_rng,
                    &mut diagnostics,
                    // Тела отряда читаются из живого реестра (`Incoming::carried_bodies` упразднено).
                    &entities,
                    // Счётчики убитых и поимённые вето — из живого синглтона.
                    kills,
                    // «Сколько уже живёт» (снято выше, до сноса) и приёмник полосы.
                    living_at_spawn_start,
                    progress,
                )
            });
            character_summary = population.summary;
            squad = population.squad;
            let mut pass_placements: Vec<Option<PopulationPlacement>> =
                population.placements.into_iter().map(Some).collect();
            // `PreparedLevel::with_characters` дописывает виды населения к уже имеющимся и смещает `kind`/`held_kind` на их число; `GameScene::prop_kinds` индексирует тот же список, смещение то же — измерено, не принято за ноль.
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
            // ⛔ Тот же приём, что `kind_offset`, по той же причине: `with_characters` ДОПИСЫВАЕТ население (`PreparedLevel::merge` умеет принести тела из фрагмента), индекс рисуемого тела смещается на длину уже лежащего списка. Ноль на всех поставочных картах — измерено.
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
            // Кеш клипов прохода продлевает кеш сцены (док поля).
            for (key, pool) in population.clip_caches.pools {
                clip_caches.pools.insert(key, pool);
            }
            for (key, clip) in population.clip_caches.clips {
                clip_caches.clips.insert(key, clip);
            }
            for (key, species) in population.clip_caches.species {
                clip_caches.species.insert(key, species);
            }
            // Тела садятся по НОМЕРАМ СУЩНОСТЕЙ, номер выдаёт реестр; сцена только что родилась, реестр пуст — номера подряд с единицы, в порядке списка прохода.
            let mut pass_stock = population.trader_stock;
            let seated = seat_bodies(
                &mut entities,
                &population.entities,
                pass_placements,
                population.stance_pools,
                &pass_drawn,
                &mut pass_stock,
                // Тела отряда садятся В СВОИ слоты живого реестра, население — в дырки.
                &population.preassigned,
            );
            let placed_anyone = !population.characters.is_empty();
            // Связать каждого бойца отряда с ЕГО телом — номером сущности. Номер приходит с КАРТЫ ПОСАДКИ ([`seat_bodies`] → `seated`): приехавший боец получает прежний слот (тело не пересоздавалось — `[ДИЗ 0x5107C0]` записи не трогает),
            // боец без тела и отряд, сформированный таблицей этой карты, — свежевыданный. Пустой [`PopulationAssembly::squad_member_bodies`] = «привязку не трогать» (деградировавшая загрузка: тела отряда лежат в реестре целыми).
            // ⛔ Прежняя `bind_squad_bodies` снимала номера со ВСЕХ и раздавала заново узкой маской — переприсваивала номера отряду при каждом заходе; у оригинала номер лежит в самой сущности с регистрации (`[ДИЗ 0x516F35: mov [ecx+4], eax]`) и переживает карту.
            for (member, index) in squad.members.iter_mut().zip(population.squad_member_bodies) {
                member.body = index.and_then(|index| seated.get(&index).copied());
            }
            if placed_anyone {
                assembly.prepared = assembly
                    .prepared
                    .with_characters(population.kinds, population.characters)
                    .map_err(GameLoadError::Prepare)?;
            }
            // Тени персонажей (`level/shadow_pass.rs`): разрешать стоит, только если есть население, которое их бросит (пустое `population.characters` — не к чему крепить `with_character_shadows`).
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
            // Нет сетки для посадки, но отряд — не вина уровня: он едет дальше нерисованным, а не теряется молча (как `population.summary` остаётся `"none"` без ошибки).
            squad = carried.squad.clone();
        }
        // Шесть стадий не выстреливают подряд после загрузки: каждая из восьми фаз объявляется ровно перед своим шагом (`enter_load_stage` выше).
        // Финальный тик «полоса на правом крае диапазона кэша (0.5)» — выше, на настоящем конце первой половины (U7); через трассу он не идёт: `LevelTrace` про фазу `Cache` уже написал, вторая запись дала бы `DuplicateStage` — поэтому полоса и трасса разведены на два канала (`enter_load_stage`).
        diagnostics.append(&mut assembly.diagnostics);
        for diagnostic in diagnostics {
            eprintln!("kdr level {level_name}: {diagnostic}");
        }
        // Не разрушающе: сессия делит один `Assets` на все уровни, очистка на каждой загрузке скрыла бы это от позднего потребителя всего прогона (корпусный тест сливает один раз, общий итог по картам).
        for (logical, resolved) in assets.texture_fallback_diagnostics() {
            eprintln!("kdr level {level_name}: texture fallback {logical} -> {resolved}");
        }
        // Размещение, которое порт не читает, — геометрия, которую он не нарисует: сказать, а не оставить сводку похожей на полное покрытие (`LevelDocument::deferred_object_placements`).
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
        // Камера садится не по габаритам уровня, а туда, где оригинал держит её до первого наведения — [`Camera::ENGINE_START_POSE`] (`[ДИЗ] sub_4B0FD0`: глаз `(0,0,0)`, взгляд `+X` и 45° вниз).
        // Это не косметика: заход кончается наведением на выделенного бойца ([`Self::select_on_level_entry`]), а сторону выбирает поиск `sub_4939E0`, берущий азимут из `цель − глаз`; с глазом по габаритам сторона получалась порта
        // («у нас камера показывает героя спереди, в оригинале — со спины»). Габариты нужны камере для дальней плоскости и орбиты (`from_bounds`), поза — `place_at` (сброс на `F` остаётся обзорной рамкой — приём порта).
        let mut camera = Camera::from_bounds(&assembly.prepared.bounds);
        // Стартовая поза движка — только для ПЕРВОЙ карты за запуск; дальше камера приезжает с предыдущей ([`Incoming::camera_pose`]: у оригинала камеры «на карту» нет).
        camera.place_at(
            incoming
                .as_ref()
                .and_then(|incoming| incoming.camera_pose)
                .unwrap_or(Camera::ENGINE_START_POSE),
        );
        // ≙ `game.camera_speed` (`sub_402CF0` @ `0x402CF0`). `Camera::CAMERA_SPEED_DEFAULT` (`1.0`) — статический инициализатор оригинала `0x6F1008`; тот перезаписывает его значением конфига на первом тике уровня (одноразовая защёлка `byte_6F11BA`) и больше не читает.
        // Порту незачем откладывать чтение до тика, различия не видно: применяется при загрузке — то же единственное значение.
        camera.set_camera_speed(system_config.float("game.camera_speed"));
        // ≙ ленивое чтение `sub_4B12D0` (флаг `0x70E790`, аксессоры `sub_4B1770`/`sub_4B17D0`/`sub_4B1830`): клип-плоскости из `Scripts/camera.txt` (поставочный: near-person 0.1 / near-free 1.0 / far 600; дефолты кода 0.1/1.0/420).
        // Оригинал читает при первом обращении, порт при загрузке сцены — тот же паттерн «прочитано один раз», что у `game.camera_speed`.
        camera.set_clip_planes(crate::level::camera::ClipPlanes::load(&assets));
        // Из того же `assembly.prepared`, который ниже уйдёт в `Self::prepared`: заимствуется до переноса, чисто CPU (`gameplay_trace_geometry`, без GPU).
        let world_trace = gameplay_trace_geometry(&assembly.prepared);
        // Строится тут же и тогда же, чисто CPU, из того же `assembly.prepared`, до переноса в `Self::prepared`.
        let camera_trace = camera_clearance_geometry(&assembly.prepared);
        // Собственный трейс запроса видимости: тот же момент и источник, своя маска (`vision_trace_geometry`). Дверные дроу из него уходят: живую половину несёт [`LevelData::door_vision`].
        let vision_world_trace = vision_trace_geometry(&assembly.prepared, &anim_skip_draws);
        eprintln!(
            "kdr level {level_name}: gameplay_trace_triangles={} vision_trace_triangles={} camera_trace_triangles={}",
            world_trace.triangle_count(),
            vision_world_trace.triangle_count(),
            camera_trace.triangle_count()
        );
        load_trace.level_leave(true).map_err(GameLoadError::Trace)?;
        // Читается до переноса `assets` в сцену.
        let strings = load_string_table(&assets);
        // Тем же порядком и по той же причине. Нечитаемый файл — не отказ загрузки: каждая реплика покажет `No such phrase:`, как у оригинала с пустой таблицей.
        let phrases = crate::logic::locale::Locale::load(&assets).unwrap_or_else(|error| {
            eprintln!("kdr level {level_name}: no locale.txt, every line will be blank: {error}");
            crate::logic::locale::Locale::default()
        });
        // Тем же порядком. Нечитаемый файл — молчащая болтовня, не отказ загрузки.
        let random_phrases = crate::logic::random_phrases::RandomPhrases::load_or_empty(&assets);
        let (hud, in_game_screens, mut ui_resources, fonts, forms, cursor_table) =
            load_interface(&assets, &strings);
        // Каталог сейвов — до переноса `assets` в сцену.
        let saves_dir = assets.base.join("saves");
        load_portraits(
            &assets,
            entities
                .walk(registry::ANY_KIND, registry::ANY_TEAM, registry::ANY_PLACE)
                .map(|(_, entry)| entry.payload().placement()),
            &mut ui_resources,
        );
        let mut scene = Self {
            level: LevelData {
                assets,
                system_config: system_config.clone(),
                name: level_name.to_owned(),
                world_trace,
                vision_world_trace,
                door_vision,
                load_trace: load_trace.clone(),
                campaign_phase: phase,
                grid_diagnostic,
                unit_inv,
                item_tables,
                item_sets,
                level_thresholds,
                prop_kinds,
                clip_caches,
                panic_table,
                strings,
            },
            world: World {
                prepared: assembly.prepared,
                gpu: None,
                gpu_error: None,
                floor_visibility: FloorVisibility::default(),
                clock_seconds: 0.0,
                gamma: video_config.gamma,
                grid,
                sealed_grid,
                squad,
                entities,
                // Реестр при сцене, в держатель не сдавался ([`super::entities`]).
                entities_lent_out: false,
                selected: None,
                squad_introduced: false,
                alignment: alignment_graph,
                anispeed,
                talk_hold: false,
                respawn_crew: Vec::new(),
                script_kill_queue: Vec::new(),
                // Тот же генератор, что отработал расстановку: один поток на весь запуск, не второй объект со своим зерном.
                rng: engine_rng,
                combat: CombatMode {
                    // Пересчитывается из ПОПУЛЯЦИИ `resync_combat_mode_silently` сразу ниже (затем `refresh_combat_mode` на первом тике хода), прежде чем кто-то прочтёт: ctor `sub_5C3240` тоже стартует синглтон В бою (`+16 = 1`), первый пересчёт его успокаивает.
                    // Условия видимости в предикате НЕТ: `sub_5C38F0` спрашивает «есть ли ЖИВОЙ враг в реестре». «Враг И виден отряду» — другой источник: список значков HUD (`sub_56C300`/`sub_56EF20`, событийный список по vismap `PlayerTeamSpectator`), не этот флаг.
                    current: true,
                    pin: None,
                },
                // Бит режима стартует вниз: `+40` `GameForm` обнуляет конструктор, поднимает только клавиша.
                hack_mode: false,
            },
            rig: CameraRig {
                trace: camera_trace,
                camera,
                // Тактический курсор — то, с чего стартует тактическая игра; свободная камера просится явно (док поля).
                tactical_cursor: true,
                free_look_enabled: false,
                person_return: None,
                grid_world_extent: None,
                // Ничто пока не действует, `EntityTake` ещё нет.
                take: None,
            },
            input: InputState {
                pressed: PressedKeys::default(),
                captured: false,
                double_click: crate::level::double_click::DoubleClick::default(),
                frame_size: (0, 0),
                ui_scale: 1,
                cursor_screen: None,
                mouse: MouseButtons::default(),
                cursor_delta: (0.0, 0.0),
                mouse_sensitivity: system_config.float("system.input.sensitivity"),
                // До первого события клавиши ничего не зажато — как `byte_70DC88` после обнуления DirectInput.
                held_keys: cursor_manager::HeldKeys::default(),
            },
            shell: ShellState {
                // На кадре построения уровня смены уровня никто не просил.
                pending_level_change: None,
                // Уровень не открывается с поднятым сюжетным роликом; поднимает `movie()`.
                movie: None,
                // На входе ничего не открыто: `sub_465160` строит ребёнка лениво, при первом `M`.
                options: None,
                // Ничего не построено, пока игрок не попросил меню (ленивость `sub_465160`, не оптимизация).
                parked_options: None,
                // Игра идёт; флаг конца поднимает только акт (`wingame`/`loosegame`).
                game_ended: None,
                pending_menu: None,
                saves_dir,
            },
            turn: TurnState {
                // До первого хода игрока обходить нечего — пятёрка на конце.
                player_walk: registry::Cursor::end(),
                active_rotation: None,
                sweep_origin: BTreeMap::new(),
                counter: 0,
                autoturn: false,
                ring: Self::seat_registered_sides(),
                panic_player: panic::PanicPlayer::new(),
                // Первым кольцо паркуется на ходе игрока, его маска пуста.
                camera_mask: hidden_movement::CameraMask::for_player_turn(),
                hidden_movement_checkboxes,
                last_progress_logged: -1.0,
            },
            outbox: CharacterOutbox {
                stance_pools: Vec::new(),
                facing: BTreeSet::new(),
                shot: None,
                throw: None,
                hit: None,
                stopped: Vec::new(),
            },
            sighting: Sighting {
                // Общего гейта тактических слоёв («сетки хексов») нет — она рисуется ВСЕГДА. [ДИЗ] У оригинала ни клавиши, ни выключателя: все 10 мест записи флагов слоёв (`sub_547BB0`) — вход в уровень (`0x50E61B`, `0x50F5E4`),
                // выделение (`0x52700B..0x52C62B`) и `PathShowDrv` (`0x5C0208..0x5C0379`), ни одного из ввода; `sub_522910` форсит `mark_exit_zone`/`mark_lands` в 1, `joint` включается при входе и не гасится.
                // Поле — липкий бит конусной подсистемы (кнопка 9): на входе L отпущена, кнопка не нажата ⇒ выключен ([ВЫВ]; конусов у порта нет, поле моделирует бит `GameForm+40`).
                zones_sticky: false,
                // Пусто на каждую загрузку: оригинал сбрасывает память «видели» там же (`sub_555550` из `sub_50E610`).
                ever_seen: std::collections::HashSet::new(),
                // Список значков пуст на каждую загрузку: у оригинала его чистит событие спавнера 4 (`sub_5705C0` → `sub_4646D0`), восстанавливает ctor формы из ключей матрицы (`sub_55DD70`), там же сброшенных.
                enemy_icon_roster: Vec::new(),
                // Список взломанной техники пуст на каждую загрузку: чистит то же событие спавнера 4 (`sub_570D30` → `sub_4646D0`), восстанавливает ТОЛЬКО сейв (`sub_56D630`); на новом уровне роботов «игрока» нет (событие 3 шлёт только смена команды).
                hack_vehicle_roster: Vec::new(),
                seen_danger: SeenDanger { live: 0, pin: None },
                squad_hostiles: Vec::new(),
            },
            overlay: GridOverlay {
                // `game.mark_path` / `game.mark_wave_front` — единственные из четырёх, которые конфиг может заглушить.
                marks_path: system_config.flag("game.mark_path"),
                marks_wave_front: system_config.flag("game.mark_wave_front"),
                // Выключено, как у оригинала (док поля); флаг просит большего.
                path_preview: false,
                cache: None,
                dirty: true,
                anchored: None,
            },
            debug: DebugFlags {
                // ⛔ Засеивается из РЕЕСТРА, намеренно не из `system_config` — они обычно различаются: поле — «что реестр сказал последним», не «на чём идёт уровень»; `refresh_live_settings` пишет поле сцены, только когда реестр УХОДИТ от этой базы.
                // Из `system_config` сломало бы всех, кто грузит уровень с явным конфигом (каждая съёмка и тест): первый тик увидел бы различие, которого игрок не вносил, и заменил закреплённые настройки профилем разработчика.
                live_settings: LiveSettings::observed(),
                // Стартует `false` независимо от желаемого: `-possess-any` через этот конструктор потребовал бы параметра во все СЕМЬ загрузчиков ради значения, которое есть только у вызывающего [`Self::load_debug`] (`shell::app::route_scene`).
                // [`Self::set_possess_any`] — тот же шов «построить простым, переопределить после», что [`Self::set_clock_seconds`]/[`Self::set_gamma`]; [`Self::load_debug`] зовёт его сразу после построения.
                possess_any: false,
                selection_diagnostics: true,
                refused_selection_diagnostics: BTreeSet::new(),
                god_teams: HashSet::new(),
                god_bodies: HashSet::new(),
                cheats_path: None,
            },
            cursor: CursorState {
                body_scratch: Vec::new(),
                object_scratch: Vec::new(),
                pick: None,
                pick_dirty: true,
                table: cursor_table,
                // Клик `NullCursorMgr` — `nullsub_1` (док поля).
                manager: CursorManager::Null,
            },
            objects: WorldObjects {
                lift_riders: Vec::new(),
                doors: level_doors,
                lift_cells,
                lifts,
                anim_parts,
                object_draws,
                level: objects::LevelObjects::from_document(&document),
                drops: crate::logic::death::WorldDrops::new(),
                // На свежей карте трупов нет; дом живёт одну карту, как сцена.
                corpses: crate::logic::death::Corpses::new(),
            },
            bus: EventBus {
                teammate_broadcast: Vec::new(),
                // `N1`: подписки на шину менеджера — кампания и `RespawnerDeadList`, оба слушают «кто-то погиб». Заводятся здесь, не в пути гибели: у оригинала наблюдатель подписывается один раз, при рождении.
                manager: {
                    let mut bus = observers::ObserverBus::new();
                    bus.subscribe(
                        observers::ObserverId::CAMPAIGN_DEATHS,
                        observers::ManagerEvent::SOMEBODY_DIED,
                    );
                    bus.subscribe(
                        observers::ObserverId::RESPAWNER_DEAD_LIST,
                        observers::ManagerEvent::SOMEBODY_DIED,
                    );
                    // Третий приёмник смерти — опыт за убийство и штраф морали (`sub_50F7F0`, обработчик типа `3` из `sub_5106A0`).
                    bus.subscribe(
                        observers::ObserverId::SHARED_EXPERIENCE,
                        observers::ManagerEvent::SOMEBODY_DIED,
                    );
                    // Четвёртый — `EnemyDetector` (`dword_710E5C`, ctor `sub_573B50` подписан ключом `3`), слот 1 = `sub_575330`: «убил члена фракции → вся фракция враг».
                    bus.subscribe(
                        observers::ObserverId::ENEMY_DETECTOR,
                        observers::ManagerEvent::SOMEBODY_DIED,
                    );
                    bus
                },
                log: std::collections::VecDeque::new(),
                trace: std::collections::VecDeque::new(),
                trace_tick: 0,
                death_strategies_run: 0,
                death_notice_after_strategies: None,
            },
            movement: MovementState {
                active: Vec::new(),
                sighting_interrupts: BTreeMap::new(),
                point_interruptions: BTreeSet::new(),
                reaction: None,
                script_tickets: BTreeMap::new(),
                next_script_ticket: 1,
            },
            inflight: CombatInFlight {
                shot: None,
                throws: Vec::new(),
                grenade_physics: None,
                last_blast: None,
                scatter_picks: 0,
                last_flight: None,
                arrivals_live: None,
                last_shot_from_rear: None,
            },
            voices: Voices {
                // Наблюдатели звука строятся на каждое тело заново (композит `sub_57EBA0` живёт на сущности): память пуста на каждую загрузку.
                vis_memory: std::collections::BTreeMap::new(),
                shoot_state: std::collections::BTreeMap::new(),
                schemes: sound_schemes,
                logic_sounds,
            },
            audio: AudioOut {
                sound: sound::SoundBridge::default(),
                // Плеер музыки пуст до `start_level_music` в хвосте загрузки: там читаются Themes.txt, эпизод и `system.sound.themes`.
                music: crate::logic::music::MusicDirector::new(),
                // Менеджер видит тот же глобальный множитель качества эффектов, что статические партикли уровня (`sub_49B820`, поле `+24`): взрыв на «низком качестве» редеет как костёр на карте.
                effects: effects::EffectManager::new(video_config.effects_quality),
                // Разобранные источники звука карты. Активация уровня — НИЖЕ, в самом конце загрузки, как шаг 4 `sub_402990`.
                sound_placements: document.sound_placements.clone(),
                sounds: LevelSounds::default(),
                effect_table,
            },
            destruction: Destruction {
                debris: Vec::new(),
                shards: Vec::new(),
                object_traces: BTreeMap::new(),
                // Лежащих предметов при загрузке нет — ни видов, ни бросков.
                scattered_looks: BTreeMap::new(),
                scattered_kinds: BTreeMap::new(),
            },
            ui: UiRoot {
                fonts,
                hud,
                resources: ui_resources,
                screens: crate::logic::screens::Screens::new(),
                forms,
                // Катсцены на входе нет — `dword_711688` в BSS, то есть ноль.
                scene_mode: crate::logic::script_scene::ScriptSceneMode::new(),
                scene_mode_size: (
                    crate::logic::interface::BASE_WIDTH,
                    crate::logic::interface::BASE_HEIGHT,
                ),
                in_game_screens,
                screen_page: 0,
                armed_screen_button: None,
            },
            questions: Questions {
                menu: None,
                exit: None,
                recruit: None,
                dismiss: None,
                bring: None,
            },
            journal: JournalUi {
                theme: 0,
                entry: 0,
                news_cursor: 0,
                // Дневник открывается в режиме показа: редактор прячет конструктор (`sub_46F210`), сам его никто не открывает.
                editor: None,
                editor_text: String::new(),
                question: None,
                stamp: 0,
                poll_due: 0.0,
            },
            navigation: Navigation {
                // Описания флагов не показаны; карта — localmap (`sub_46F5B0` зажигает `localmap`, `this+124 = 1`), городская не разобрана.
                flag_desc: None,
                flag_desc_ok_pressed: false,
                mode: 0,
                episode: None,
                // Реестр карт на входе: ветка `sub_52C870` на каждом `UsualLevelEnter` — приехавший список дополняется текущим именем, новое имя взводит «есть новая карта». Первая загрузка (без `Incoming`) — пустой список и взведённый флаг, как новая игра оригинала.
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
                dirty: {
                    let (levels, mut dirty) = incoming
                        .as_ref()
                        .and_then(|incoming| incoming.maps.clone())
                        .unwrap_or_default();
                    if levels.iter().all(|name| name != level_name) {
                        dirty = true;
                    }
                    dirty
                },
                map: None,
                flags: Vec::new(),
                flag_rows: None,
            },
            database: Database {
                hot_line_key: String::new(),
                hot_line_table: None,
                handbook: incoming
                    .as_ref()
                    .and_then(|incoming| incoming.handbook.clone())
                    .unwrap_or_else(crate::logic::handbook::Handbook::new),
                page: 0,
                cursor: [(0, 0); 4],
                catalog: None,
                stamp: 0,
                seen: 0,
                banner: None,
                activated: false,
            },
            inventory: InventoryUi {
                slot_table: None,
                held: None,
                // Память пуста до первого открытия экрана — состояние, которое оставляет `SlotStrategy::Fill`.
                cells: crate::logic::slot_view::CellMemory::new(),
                // Свежий leveluper без прибавок: `sub_58AA00` обнуляет `this+12..+40`.
                leveluper_temps: [0; crate::logic::levelup::TRAIT_COUNT],
                icon_interest: crate::logic::slot_view::IconInterest::new(),
                corpse_shelf: None,
                storebox: None,
                storebox_open: false,
            },
            trade: TradeUi {
                cells: crate::logic::slot_view::CellMemory::new(),
                purse: incoming
                    .as_ref()
                    .and_then(|incoming| incoming.purse)
                    .unwrap_or_else(crate::logic::trade::Purse::new),
                slot_table: None,
                trader_table: None,
                counter: Vec::new(),
                selected: 0,
                // До первого клика по торговцу партнёра нет — состояние «открывать экран торговли не с кем», не пустое значение по умолчанию.
                with: None,
                pending: None,
            },
            approaches: PendingApproaches {
                use_: None,
                hack: None,
                shipment: None,
                object: None,
                // Полки трупа и подхода к нему до первого клика нет — то же состояние «открывать не о чем», что у `trade_with`.
                corpse: None,
            },
            say: SayState {
                phrases,
                // До первого `say` окна нет: состояние «очередь актов идёт своим ходом».
                window: None,
                random_phrases,
                screen_before: crate::logic::screens::GameScreenState::None,
            },
            messages: MessageLog {
                lines: Vec::new(),
                scroll: 0,
                // Конструктор `sub_463200` оставляет ленту утопленной (`f24 = f22`); поднятие на пол-окна делает первый пост уровня (`sub_56E350`).
                extent: MessageExtent::Hidden,
                extent_anim: 0.0,
                arrow_hover: None,
            },
        };
        // Sentinel-кадр драйвера: `current == 7` стартует ход слота 0 и никого не тикает (`crate::logic::turn_ring`). У оригинала это первый кадр после входа; здесь прокачивается один раз при загрузке, чтобы очки хода были восстановлены до любого чтения, дальше — `GpuScene::tick`.
        // Ростер печатается один раз до любого хода: иначе живой лог называет тела индексами и не говорит, кто это и откуда стартовал.
        scene.log_population_roster();
        // Разрушенное в прошлый заход восстанавливается ДО первого хода — флаги/меши/рёбра/мемо, чтобы расстановка и первая команда PassField не видели воскресшую мебель (класс `sub_436BF0` оригинала применяет секции `levels.dat` при входе).
        scene.restore_destroyed_objects();
        // Контракт §4: `alignment.txt` только что разобран `load_population` с нуля; каждый `alignment(a,b,rel)`, который кампания ставила на прежних картах, возвращается поверх по порядку записи. Выше всех потребителей таблицы — пересчёт боевого режима ниже спрашивает, кто чей враг.
        scene.replay_alignment_overrides();
        // Кампания узнаёт, какой это уровень и кто в отряде — этого ждёт `context(h_house,0) & hero(player)`. Выше `pump_turn_ring`: тот гонит sentinel-кадр драйвера, начинающий первый ход игрока и шлющий первый `on_start_turn` кампании.
        // Сигнал — импульс: триггер `context(X) & on_start_turn : …` видит этот первый ход, только если контекст уже объявлен; ниже насоса каждый такой триггер молча терял бы первый ход на каждом уровне.
        scene.announce_level_to_campaign();
        // Порядок `sub_5C2A50` — причина существования `sub_5C3AC0`: логика игры сбрасывается ТИХО (`sub_5C2970` → `sub_5C3AC0`, без выдачи ОД и событий), затем уровень строится и громкий пересчёт (`sub_5C3D60(1)`) идёт поверх.
        // Здесь это `resync_combat_mode_silently`, затем `refresh_combat_mode` из `pump_turn_ring`: без тихого ctor-овский `combat_mode: true` читался бы как ИЗМЕНЕНИЕ на уровне с недружественным населением (`command`, `factory`, `suburbia`), и порт выдал бы полный ход ОД на входе.
        scene.resync_combat_mode_silently();
        scene.pump_turn_ring();
        scene.select_on_level_entry();
        // Узел 1 из шести: `[ДИЗ 0x50C87C]` — ПОСЛЕДНИЙ содержательный шаг загрузки, прямо перед
        // полосой 100 % (порядок тот же):
        // ```text
        // 0x50c87c  call 0x510000    ; боевая стойка всем людям сторон 2 и 4
        // 0x50c881  call 0x50dbc0    ; очки хода всем записям
        // 0x50c886  push 0 / push 3 / call 0x50f780   ; событие 3 каждой записи
        // 0x50c8b6  mov dword [esp], 0x3f800000       ; полоса = 100 %
        // ```
        scene.recompute_alert_stances();
        scene.refill_every_bodys_move_points();
        scene.broadcast_level_loaded();
        // Тема карты стартует в момент входа (`sub_50E370`, событие 1) — после расстановки и пересчёта боевого режима, рядом с активацией источников звука карты.
        scene.start_level_music();
        // ≙ шаг 4 «Старта уровня» `sub_402990`: слот 8 мира → `PoLGameLevel` слот 4 = `sub_420A50`. Стоит ПОСЛЕ всей загрузки: активация тратит жребии общего `rand()` (выбор имени зацикленному, разброс старта каждому), до неё их тратит расстановка; смена порядка сдвинула бы расстановку.
        scene.activate_level_sounds();
        Ok(scene)
    }
}
