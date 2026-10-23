//! Стадии главного конструктора `GameScene`: каждая стадия — один шаг загрузки уровня в исходном порядке (эмиссии трассы, тики полосы, `eprintln!`, жребии и обращения к глобалам идут ровно как раньше).

use crate::level::assets::LevelAssets;
use crate::level::assets::LightmapAtlasTexture;
use crate::level::scene::*;
use crate::logic::placement::PopulationPlacement;

/// Куски геометрии с этажом и меткой анимируемой детали — вход `assemble_static_level`.
/// Куски уровня: этаж, метка размещения и пересчёт второго набора UV в координаты файла.
pub(super) type PlacedPieces = Vec<(RenderPiece, Floor, Option<PartTag>, [f32; 4])>;

/// Сетка, причина её отсутствия и запечатанная копия.
type GridParts = (Option<Grid>, Option<String>, Option<SealedGrid>);

/// Общее окружение стадий: то, что конструктор несёт от первой до последней стадии.
pub(super) struct LoadStages<'a> {
    pub(super) assets: &'a Rc<Assets>,
    pub(super) level_name: &'a str,
    pub(super) system_config: &'a SystemConfig,
    pub(super) incoming: Option<&'a Incoming>,
    pub(super) give: Option<&'a str>,
    pub(super) phase: Option<u32>,
    pub(super) load_trace: &'a mut LevelTrace,
    pub(super) progress: LoadProgressSink<'a>,
    pub(super) diagnostics: BTreeSet<String>,
    /// Загрузка из сейва: тела строятся из файла (`super::population::restore_population`).
    pub(super) restore: Option<super::population::RestorePlan<'a>>,
}

/// Документ уровня, шейдер и геометрия для сборки.
pub(super) struct DocumentStage {
    pub(super) document: LevelDocument,
    pub(super) shader: ShaderFile,
    pub(super) geometry_source: &'static str,
    pub(super) pieces: PlacedPieces,
    pub(super) bounds: Obb3,
}

/// Итог стадии «кэширование»: собранный уровень и то, что сборка отдаёт сцене.
pub(super) struct CacheStage {
    pub(super) assembly: StaticAssembly,
    pub(super) anim_parts: Box<[AnimatedPart]>,
    pub(super) object_draws: BTreeMap<usize, Vec<usize>>,
    pub(super) anim_skip_draws: Vec<usize>,
    pub(super) door_vision: Box<[Box<[WorldTrace]>]>,
}

/// Итог стадии «проходимость»: сетка и всё, что от неё зависит до расстановки.
pub(super) struct PassStage {
    pub(super) grid: Option<Grid>,
    pub(super) grid_diagnostic: Option<String>,
    pub(super) sealed_grid: Option<SealedGrid>,
    pub(super) level_doors: doors::Doors,
    pub(super) lift_cells: doors::LiftCells,
    pub(super) lifts: BTreeMap<String, doors::Door>,
}

/// Таблицы населения: деградировавшие значения, которые расстановка заменяет настоящими.
pub(super) struct PopulationParts {
    pub(super) squad: Squad,
    pub(super) unit_inv: Option<unit_inv::UnitInv>,
    pub(super) item_tables: ItemTables,
    pub(super) clip_caches: ClipCaches,
    pub(super) item_sets: ItemSets,
    pub(super) level_thresholds: crate::logic::experience::LevelThresholds,
    pub(super) prop_kinds: BTreeMap<String, usize>,
    pub(super) kind_keys: BTreeMap<String, usize>,
    pub(super) person_skin_kinds: BTreeMap<String, [Option<usize>; 6]>,
    pub(super) alignment_graph: alignment::Alignment,
    pub(super) panic_table: panic::PanicTable,
    pub(super) character_summary: String,
    pub(super) shadow_summary: String,
    /// Трупы без записи, нарисованные из сейва, — их показ кладёт `GameScene::lay_restored_corpses`.
    pub(super) restored_corpses: Vec<RestoredCorpse>,
}

/// Труп из сейва после прохода видов: что было в файле, его фигура и строка клипов.
pub(in crate::level::scene) struct RestoredCorpse {
    pub(in crate::level::scene) saved: crate::logic::saves::SaveCorpse,
    pub(in crate::level::scene) drawn: Option<usize>,
    pub(in crate::level::scene) pools: Option<BodyPools>,
}

/// Звуковые таблицы уровня.
pub(super) struct SoundStage {
    pub(super) sound_schemes: sound::SoundSchemes,
    pub(super) logic_sounds: crate::logic::logic_sounds::LogicSounds,
    pub(super) effect_table: EffectTable,
}

/// Результат входа кампании в уровень: фаза расстановки и смена эпизода.
#[derive(Clone, Copy)]
pub(super) struct CampaignEntry {
    pub(super) effective_phase: i32,
    pub(super) episode_changed: bool,
}

/// Строки сводки загрузки, собираемые по ходу стадий.
pub(super) struct LoadSummary {
    pub(super) geometry_source: &'static str,
    pub(super) lightmap_summary: String,
    pub(super) halo_summary: String,
    pub(super) particle_summary: String,
    pub(super) character_summary: String,
    pub(super) shadow_summary: String,
}

/// Камера и три трассировочных набора, построенных по собранной геометрии.
pub(super) struct CameraStage {
    pub(super) camera: Camera,
    pub(super) world_trace: WorldTrace,
    pub(super) fire_world_trace: WorldTrace,
    pub(super) camera_trace: WorldTrace,
    pub(super) vision_world_trace: WorldTrace,
    /// Геометрия проекции декалей ([`decal_trace_geometry`]); общая с менеджером событийных эффектов.
    pub(super) decal_trace: std::sync::Arc<WorldTrace>,
}

/// Текст, интерфейс и каталог сейвов.
pub(super) struct InterfaceStage {
    pub(super) strings: crate::data::str_res::StringTable,
    pub(super) phrases: crate::data::locale::Locale,
    pub(super) random_phrases: crate::logic::random_phrases::RandomPhrases,
    pub(super) hud: Option<crate::level::hud::Hud>,
    pub(super) in_game_screens: BTreeMap<String, crate::logic::interface::Screen>,
    pub(super) ui_resources: crate::level::ui::UiResources,
    pub(super) fonts: crate::model::font_mgr::FontMgr,
    pub(super) forms: crate::logic::hidden_movement_screen::FormMgr,
    pub(super) cursor_table: crate::logic::cursors::CursorTable,
    pub(super) saves_dir: std::path::PathBuf,
}

impl LoadStages<'_> {
    /// Объявляет начало фазы загрузки (запись в трассу и тик полосы).
    fn enter(&mut self, stage: LoadStage) -> Result<(), GameLoadError> {
        enter_load_stage(self.load_trace, &mut *self.progress, stage)
    }

    /// Шаги «шейдеры» и «геометрия»: документ, материалы набора и куски геометрии с границами.
    pub(super) fn load_document_stage(
        &mut self,
        level_bytes: &[u8],
    ) -> Result<DocumentStage, GameLoadError> {
        let level_name = self.level_name;

        // Шаг «шейдеры»: набор карты, `effects.shader`, `units.shader`. У оригинала в статусе голое имя уровня без суффикса (`str_res` = `%s`).
        self.enter(LoadStage::Level)?;
        let document =
            LevelDocument::parse(level_name, level_bytes).map_err(GameLoadError::Document)?;
        let shader = load_material_registry(self.assets, level_name, &mut self.diagnostics)?;
        // Шаг «геометрия»: разбор `general/basis` в отрисовываемые куски.
        self.enter(LoadStage::Geometry)?;
        // Рендер идёт из `general/basis` — потока, который рисует сам оригинал; репозитории полов MASCEV04 — запасной путь для документа без такой секции. Они декодируются в любом случае: питают трассировку и корпусную проверку.
        let (geometry_source, pieces, bounds) = match document.basis.as_ref() {
            Some(basis) => self.project_basis_pieces(&document, basis)?,
            None => self.project_fallback_pieces(&document)?,
        };
        Ok(DocumentStage {
            document,
            shader,
            geometry_source,
            pieces,
            bounds,
        })
    }

    /// Геометрия из `general/basis` плюс размещённые объекты.
    fn project_basis_pieces(
        &mut self,
        document: &LevelDocument,
        basis: &BasisGeometry,
    ) -> Result<(&'static str, PlacedPieces, Obb3), GameLoadError> {
        // `general/basis` заменяет репозитории полов, но НЕ размещённые объекты: оригинал грузит их отдельной секцией (шаг 13) поверх геометрии мира.
        // Шаг «объекты» объявляется здесь, не до `match`: в этой ветке расстановка объектов — отдельный вызов, и фаза стоит ровно перед ним.
        self.enter(LoadStage::Objects)?;
        let objects = project_placed_objects(document);
        let bounds = objects
            .iter()
            .fold(basis_bounds(basis), |bounds, (_, render, _)| {
                obb_union(&bounds, &render.bounds)
            });
        let mut pieces: PlacedPieces = project_basis_geometry(basis)?
            .into_iter()
            .map(|(piece, floor, second_uv)| (piece, floor, None, second_uv))
            .collect();
        // У размещённых объектов нет метки этажа `general/basis`: им явный `Unassigned`, видимы при любом переключателе этажей.
        // Куски анимируемой детали метятся (сборка вернёт индексы дроу и локальные матрицы для выборки дорожки); метятся ВСЕ размещённые куски (дорожки `None` у статичных): сборке нужен дроу каждого размещения, чтобы разрушение нашло геометрию.
        for (placement, render, local_worlds) in objects {
            for (index, piece) in render.pieces.into_iter().enumerate() {
                let local = local_worlds
                    .as_ref()
                    .and_then(|worlds| worlds.get(index).copied());
                let part = PartTag { placement, local };
                pieces.push((piece, Floor::Unassigned, Some(part), SECOND_UV_AS_IS));
            }
        }
        Ok(("general/basis", pieces, bounds))
    }

    /// Запасной путь без `general/basis`: пол и объекты одной функцией.
    fn project_fallback_pieces(
        &mut self,
        document: &LevelDocument,
    ) -> Result<(&'static str, PlacedPieces, Obb3), GameLoadError> {
        // Фолбэк без `general/basis`: одна функция строит и пол, и объекты, на два шага не разнести. Фаза «объекты» эмитится РОВНО ОДИН раз на любом пути — иначе трасса недосчиталась бы стадии, а полоса замерла бы на левом краю геометрии.
        self.enter(LoadStage::Objects)?;
        let renders = project_static_and_placed_meshes(document);
        let bounds = renders.iter().fold(Obb3::empty(), |bounds, placed| {
            obb_union(&bounds, &placed.render.bounds)
        });
        // Фолбэк не классифицирует этажи (`project_basis_geometry`): геометрия `Unassigned`, видима при любом `FloorVisibility`. Метки анимируемых деталей — как в главной ветке; метится КАЖДЫЙ размещённый кусок.
        let mut pieces: PlacedPieces = Vec::new();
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
                pieces.push((piece, Floor::Unassigned, part, SECOND_UV_AS_IS));
            }
        }
        Ok(("transient/floors", pieces, bounds))
    }

    /// Шаг «освещение»: атлас лайтмапов, если он включён и есть в документе.
    pub(super) fn load_lightmap_stage(
        &mut self,
        document: &LevelDocument,
        lightmaps_enabled: bool,
    ) -> Result<(Option<DecodedTexture>, String), GameLoadError> {
        let lightmap_summary;
        // Шаг «освещение» — УСЛОВНЫЙ, под тем же ключом, что атлас: у оригинала весь блок лайтмапов под `if (sub_48F550("system.video.lightmaps"))`, при выключенных фаза `ld_loadlevellght` не эмитится вовсе (полоса с `0.27` сразу на `0.4`, спека §1.3).
        // Гейт — тот же `lightmaps_enabled`, что у `match` ниже, и не зависит от наличия атласа: карта без лайтмапа у оригинала фазу проходит, грузить нечего.
        if lightmaps_enabled {
            self.enter(LoadStage::Lightmap)?;
        }
        let lightmap = match (lightmaps_enabled, document.lightmap.as_ref()) {
            (true, Some(atlas)) => {
                lightmap_summary = format!("{}x{}", atlas.width, atlas.height);
                if let Some(bogus) = atlas.declared_size_mismatch {
                    self.diagnostics.insert(format!(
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
        Ok((lightmap, lightmap_summary))
    }

    /// Шаг «кэширование»: сборка статического уровня, анимируемые детали и дверная видимость, затем небо.
    pub(super) fn build_cache_stage(
        &mut self,
        document: &LevelDocument,
        pieces: PlacedPieces,
        bounds: Obb3,
        shader: &ShaderFile,
        lightmap: Option<DecodedTexture>,
    ) -> Result<CacheStage, GameLoadError> {
        let assets = self.assets;
        // Шаг «кэширование...» (`ld_loadlevelend`) — сборка статического уровня: куски, материалы и текстуры сводятся в один `PreparedLevel`. У оригинала последняя фаза первой половины, у порта здесь; порядок не переставлен (см. док функции).
        self.enter(LoadStage::Cache)?;
        let mut assembly = assemble_static_level(assets, pieces, bounds, shader, lightmap)?;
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
                    placement: index,
                    tracks: placement.anim.clone(),
                    draws: anim_draws.get(&index).cloned().unwrap_or_default(),
                })
                .collect()
        };
        // Индексы дроу КАЖДОГО размещения (не только анимируемого): сцена держит их ради разрушения — скрыть объект = опустошить геометрию его дроу в слепке.
        let object_draws = std::mem::take(&mut assembly.object_draws);
        // Грани анимируемых деталей в СЫРОМ кадре меша, по одному [`WorldTrace`] на дроу (параллельно [`AnimatedPart::draws`]). Запрос видимости переводит сегмент обратной матрицей `выборка дорожки × локальная`:
        // как у оригинала ({ДИЗ sub_427D40}: сегмент × обратной +611, грани в сыром кадре, sub_4B29D0), открытая створка перестаёт резать луч, физически уехав из проёма.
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
        let assembly = self.merge_skybox(assembly, bounds)?;
        Ok(CacheStage {
            assembly,
            anim_parts,
            object_draws,
            anim_skip_draws,
            door_vision,
        })
    }

    /// Небо уровня: шесть граней дописываются к собранной геометрии.
    fn merge_skybox(
        &mut self,
        mut assembly: StaticAssembly,
        bounds: Obb3,
    ) -> Result<StaticAssembly, GameLoadError> {
        let assets = self.assets;
        let level_name = self.level_name;
        let system_config = self.system_config;
        // Небо: обычная шестигранная геометрия, ссылка по уровню — колонка `Longshot` `Scripts/levels.txt` (recon `MULTIPASS-AND-SKY.md` Q4). Любое отсутствие/негодность ссылки терпится (`load_skybox` ошибок не возвращает): добавляется лишь диагностика.
        // ≙ `game.environment` (`0x413AA3`): шесть граней синтезируются движком и присутствуют всегда, гейт ТОЛЬКО этот ключ (`neg/sbb/and 6` кладёт в `LongShot+2004` `6` или `0`): весь куб или ничего. Дефолт `1`;
        // выключенный ключ пропускает `load_skybox` целиком — «ноль граней» порта.
        let environment_enabled = system_config.flag("game.environment");
        if !environment_enabled {
            self.diagnostics
                .insert("no skybox: game.environment 0".to_owned());
        }
        if let Some(sky) = environment_enabled
            .then(|| load_skybox(assets, level_name, bounds, &mut self.diagnostics))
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
        Ok(assembly)
    }

    /// Шаг «эффекты»: ореолы, частицы, материалы боевых эффектов и сетка гексов.
    pub(super) fn load_effects_stage(
        &mut self,
        document: &LevelDocument,
        mut assembly: StaticAssembly,
        video_config: &crate::core::config::VideoConfig,
    ) -> Result<(StaticAssembly, String, String), GameLoadError> {
        let assets = self.assets;
        let mut halo_summary = "none".to_owned();
        let mut particle_summary = "none".to_owned();
        // Спрайты ореолов (`recon/HALO-EFFECTS.md`) и системы частиц (`level/particles.rs`) — из одних и тех же размещений `general/floors/*/effect/*`. Любой сбой терпится и сообщается: уровень без таблицы эффектов или материала спрайта рисуется как раньше.
        // ⛔ Шаг «эффекты» — тот, чей диапазон в оригинале ЧУЖОЙ: `{ДИЗ 0x41FB3F}` читает пару кэша `(0.4, 0.5)` вместо своей `(0.37, 0.385)`: полоса прыгает вперёд, на следующем шаге едет назад. Воспроизводится в `LoadStage::range_index`.
        self.enter(LoadStage::Effects)?;
        let effects = load_effects(
            assets,
            document,
            video_config.effects_quality,
            &mut self.diagnostics,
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
            .with_grid_materials(load_grid_materials(assets, &mut self.diagnostics))
            .map_err(GameLoadError::Prepare)?;
        Ok((assembly, halo_summary, particle_summary))
    }

    /// Шаг «проходимость»: сетка, реестры дверей и лифтов, память употреблённого.
    pub(super) fn build_pass_stage(
        &mut self,
        document: &LevelDocument,
    ) -> Result<PassStage, GameLoadError> {
        let (grid, grid_diagnostic, mut sealed_grid) = self.load_pass_grid()?;
        let mut level_doors = self.build_door_registry(document, &mut sealed_grid);
        let (lift_cells, lifts) = self.register_lifts(document, &mut sealed_grid);
        self.finish_door_registry(document, &mut level_doors);
        Ok(PassStage {
            grid,
            grid_diagnostic,
            sealed_grid,
            level_doors,
            lift_cells,
            lifts,
        })
    }

    /// Читает сетку проходимости и запечатывает её копию.
    fn load_pass_grid(&mut self) -> Result<GridParts, GameLoadError> {
        let assets = self.assets;
        let level_name = self.level_name;
        // Всё население уровня. `grid` остаётся на `Self` для `-entry N` (`Self::aim_camera_at_entry`), без повторного разбора `.grid`. Любая причина пустого населения (нет сетки, нет спавн-таблицы, провал skin/species/clip тела)
        // терпится самой `load_population` (диагностика, не провал), как у `load_effects`.
        // Шаг «проходимость»: `models/<карта>.grid` — сетка, ради которой у оригинала фаза `ld_loadlevelpass`; у оригинала она третья, у порта предпоследняя.
        self.enter(LoadStage::Pass)?;
        let (grid, grid_diagnostic) = load_grid(assets, level_name);
        if let Some(reason) = &grid_diagnostic {
            self.diagnostics.insert(format!("no population: {reason}"));
        }
        // Запечатывается один раз здесь, рядом с сырым разбором — не пересоздавать на каждый вызов `grid_overlay_layers` (`GameScene::sealed_grid`).
        let sealed_grid = grid.clone().map(SealedGrid::seal);
        Ok((grid, grid_diagnostic, sealed_grid))
    }

    /// Реестр дверей: правило оригинала, псевдонимы и запечатка клеток объектов-владельцев.
    fn build_door_registry(
        &mut self,
        document: &LevelDocument,
        sealed_grid: &mut Option<SealedGrid>,
    ) -> doors::Doors {
        // Реестр — правило оригинала (`sub_532750`): только флагированные блоки; нефлагированные следы имён оригинал не запечатывает нигде {ДИЗ}.
        // Строится по ЗАПЕЧАТАННОЙ сетке: в неё пишут рёбра двери.
        let mut level_doors = sealed_grid
            .as_ref()
            .map_or_else(doors::Doors::default, |sealed| {
                doors::Doors::from_grid(sealed)
            });
        // Баг владельца #6b: проход алиасинга — каждое `use`-размещение получает в реестре ПСЕВДОНИМ своего имени на существующие клетки (след AABB ∩ реестр; `depot01a` → клетка решётки `griddoor`).
        // Корпус и запечатка не меняются (алиас, не новый допуск); клип даёт проход `max_clip_seconds` ниже (детали размещения с тем же `Name`).
        if let Some(sealed) = sealed_grid.as_ref() {
            alias_placement_names(&mut level_doors, sealed, &document.object_placements);
        }
        // Хвост `sub_436100`: каждый клеткоблокирующий объект запечатывает свои клетки при построении сущностей уровня, поверх авторских цен `.grid` И запечатки загрузчика.
        // Здесь, до первого `PassField::compute`: поставочные сетки эти клетки закрытыми НЕ пишут (6398 из 7251 разбираются полностью проходимыми), отряды ходили сквозь закрытые двери, дроны вставали под мусорные баки.
        // Запечатывают владельцы-размещения ({ДИЗ 0x436100}): имя `.grid` без размещения (`door_main1` police_dept, `cbdoor` radar) остаётся открытым проёмом.
        let owners: std::collections::BTreeSet<String> = document
            .object_placements
            .iter()
            .map(objects::LevelObject::from_placement)
            .filter(|object| !object.name.is_empty())
            .map(|object| object.name)
            .collect();
        if let Some(sealed) = sealed_grid.as_mut() {
            level_doors.seal_owned(sealed.door_edges_mut(), |name| owners.contains(name));
        }
        level_doors
    }

    /// Лифты уровня: клетки, живые записи и длительности клипов.
    fn register_lifts(
        &mut self,
        document: &LevelDocument,
        sealed_grid: &mut Option<SealedGrid>,
    ) -> (doors::LiftCells, BTreeMap<String, doors::Door>) {
        let level_name = self.level_name;
        // Длительности клипов дверей — из дорожек ключей записей объектов ({ДАН}). Детали одной двери — placements с одним `Name`; оригинал берёт максимум по деталям (`sub_426740`, `cmovbe` в цикле) — `max_clip_seconds` то же.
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
                        animating: false,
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
            // Начальная перестановка ctor `sub_437550` → `sub_437A10`: рёбра платформы переписываются по высотам клеток ДО первого хода (нижнее положение, клетки на авторской высоте). Авторские рёбра `.grid` платформы открыты к верхнему этажу и закрыты к земле: без этого шага на второй этаж идут в обход лифта, а обратно пути нет.
            // Высота клеток здесь — авторская (`.grid`), а у оригинала `a4` = Z дорожки на текущей фазе ({ДИЗ sub_4275D0/sub_4282E0 пишут +2436}): расхождение сотые доли метра, внутри допуска 0.6.
            if let Some(sealed) = sealed_grid.as_mut() {
                for name in lift_cells.names() {
                    if let Some(group) = lift_cells.group(name) {
                        doors::write_lift_edges(sealed.door_edges_mut(), &group.edges);
                    }
                }
            }
            eprintln!(
                "kdrport level {level_name}: {} lift(s) registered: {} (ElevatorProperty, \
                 sub_437550/sub_437A10)",
                lifts.len(),
                lift_cells
                    .names()
                    .map(|name| format!(
                        "{name} ({})",
                        lift_cells
                            .group(name)
                            .map_or(0, |group| group.platform.len())
                    ))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
        (lift_cells, lifts)
    }

    /// Длительности клипов дверей и память «уже употреблено».
    fn finish_door_registry(&mut self, document: &LevelDocument, level_doors: &mut doors::Doors) {
        let level_name = self.level_name;
        for placement in &document.object_placements {
            if let Some(name) = placement.name() {
                level_doors.max_clip_seconds(name, placement.anim_seconds());
            }
        }
        // Баг владельца #4: при входе восстанавливается ТОЛЬКО мемо «уже употреблено» дерева 1 `level_objects_data` (`sub_57A760`, клик-путь `sub_56FE80`): на нём коротит гейт употребления (`sub_57A7F0`).
        // ОТКРЫТОСТЬ НЕ ВОССТАНАВЛИВАЕТСЯ: байт фазы двери читал бы `sub_524280` → `Entity::SetOpen`, но чтение скользящей секции `levels.dat` на обычных перезаходах МИМО, и клик-открытая дверь запирается каждый заход **{ВЕЩ}**
        // (дверь к Сам-Ли). «Навсегда открытой» дверь делают только триггеры `_doors.act`. Стоит ПОСЛЕ `seal_all` (запечатка остаётся) и ПОСЛЕ `max_clip_seconds`; память здесь НЕ пишется — только метки живого реестра.
        // Память «употреблено» ключуется картой: одноимённые двери разных карт не путаются.
        crate::logic::door_memory::enter_level_map(level_name);
        let remembered_used = crate::logic::door_memory::used_names();
        if !remembered_used.is_empty() {
            for name in &remembered_used {
                level_doors.mark_used(name);
            }
            eprintln!(
                "kdrport level {level_name}: door memo restored -- {} used object(s) \
                 (levels.dat level_objects_data, sub_57A760)",
                remembered_used.len()
            );
        }
    }

    /// Шаг «звуки»: схемы голосов, звуки интерфейса и таблица эффектов.
    pub(super) fn load_sound_stage(
        &mut self,
        document: &LevelDocument,
    ) -> Result<SoundStage, GameLoadError> {
        let assets = self.assets;
        // В отличие от таблиц выше, к сетке не относится: `sub_448F40` читает её при первом использовании, не на уровень, а уровень без тел остаётся слышимым миром. CP1251 в ячейках описания в ключ поиска не попадает (все имена схем и событий — ASCII).
        // Шаг «звуки»: звуковые схемы уровня и источники звука самой карты (`U8`).
        self.enter(LoadStage::Sounds)?;
        // Запись узла `sound`, которую порт не прочитал, — ТИШИНА там, где у оригинала звук; показывать счётчик в сводке загрузки, как у брата-эффекта (`load_effects`). `{ДАН}` на всех 32 поставочных картах ноль.
        if !document.deferred_sound_placements.is_empty() {
            self.diagnostics.insert(format!(
                "{} sound source(s) unreadable",
                document.deferred_sound_placements.len()
            ));
        }
        let sound_schemes = match assets.asset_bytes("scripts/species/sounds.txt") {
            Ok(bytes) => sound::SoundSchemes::parse(&String::from_utf8_lossy(&bytes)),
            Err(error) => {
                self.diagnostics
                    .insert(format!("species sound schemes: {error}"));
                sound::SoundSchemes::default()
            }
        };
        // Cue-таблица UI-звуков ≙ ленивая инициализация `SndPlayerImp` (флаг `dword_70FEE8` + читатель `sub_557790` при первом `sub_558BF0`). Нечитаемый файл — деградация, как у схем выше: тишина пяти точек, не падение.
        let logic_sounds = match crate::logic::logic_sounds::LogicSounds::load(assets) {
            Ok(sounds) => sounds,
            Err(error) => {
                self.diagnostics.insert(format!("logic sounds: {error}"));
                crate::logic::logic_sounds::LogicSounds::default()
            }
        };
        // `load_effects` разбирает тот же файл, но лишь когда карта ставит статичный эффект, и отбрасывает таблицу. Звуки ударов и взрывов называют системы, которых не упоминает ни одно размещение (`hit_small_sparks`, `model_destruct`, …),
        // поэтому таблица живёт дольше загрузки и есть на картах без размещённых эффектов.
        let effect_table = match assets.effects_table_text() {
            Ok(text) => EffectTable::parse(&text),
            Err(error) => {
                self.diagnostics
                    .insert(format!("no effect sounds: {error}"));
                EffectTable::default()
            }
        };
        Ok(SoundStage {
            sound_schemes,
            logic_sounds,
            effect_table,
        })
    }

    /// Вход кампании в уровень: эпизод, фаза расстановки (с `-phase`) и признак смены эпизода.
    pub(super) fn resolve_campaign_phase(&mut self) -> CampaignEntry {
        let assets = self.assets;
        let level_name = self.level_name;
        let phase = self.phase;
        // Часть слота 11 спавнера `sub_54DD60`, ДО расстановки: ФАЗА кампании выбирает строки
        // спавн-таблицы. `Campaign::enter_level` читает строку `levels.txt`: эпизод, восемь
        // выходов, стоит ли фаза или обнуляется (живёт в пределах эпизода). `-phase` — отладочное
        // переопределение ПОСЛЕ `enter_level` (иначе смена эпизода стёрла бы фазу);
        // `GameScene::campaign_phase` хранит ФЛАГ, не значение (`debug_flags.rs`). Смена ЭПИЗОДА
        // нужна стирке `levels.dat` (`sub_5106E0` пересоздаёт файл пустым), но НЕ памяти счётчиков:
        // чистил бы их `sub_579DA0` (событие 4), а он СПИТ **{ВЕЩ}** (записи трёх карт одной партии
        // вперемешку, `lor` жив после `phase(1)`); счётчики вечны в пределах партии
        // ([`crate::logic::kills`]).
        let episode_before =
            crate::logic::campaign::peek(crate::logic::campaign::Campaign::episode).unwrap_or(0);
        let effective_phase = {
            let table = LevelTable::load(assets);
            if let Err(error) = table.as_ref() {
                self.diagnostics
                    .insert(format!("campaign: cannot read levels.txt: {error}"));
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
            "kdrport level {level_name}: campaign episode {} phase {effective_phase}{}",
            crate::logic::campaign::peek(crate::logic::campaign::Campaign::episode).unwrap_or(0),
            if phase.is_some() {
                " (-phase override)"
            } else {
                ""
            }
        );
        CampaignEntry {
            effective_phase,
            episode_changed,
        }
    }

    /// Начало второй половины полосы, снос прошлого захода и дисковая память уровней; возвращает «сколько уже живёт».
    pub(super) fn begin_level_bookkeeping(
        &mut self,
        entities: &mut registry::Registry<Body>,
        has_grid: bool,
        entry: CampaignEntry,
    ) -> i32 {
        let CampaignEntry {
            effective_phase,
            episode_changed,
        } = entry;
        let incoming = self.incoming;
        // Сносы захода — `{ДИЗ 0x54E267}` (событие 1, `UsualLevelEnter` `sub_5107C0`) ДО
        // расстановки `{ДИЗ 0x54E294}` ([`level_enter_sweep`]); новая игра (`incoming == None`) и
        // карта без сетки — полная стёрка. Стёрка и расстановка идут через живой синглтон убитых
        // [`crate::logic::kills`]: стёрка опустошает его ДО расстановки, расстановка читает и
        // ДОПОЛНЯЕТ (find-or-create). Два ПОСЛЕДОВАТЕЛЬНЫХ захвата: один на оба блока нельзя
        // (внутри `?`, живое заимствование из RefCell не вынести). Финальный тик первой половины —
        // правый край кэша (0.5), дальше вторая половина.
        (self.progress)(ProgressTick::Stage(LoadStage::Cache, 1.0));
        // U7: первая эмиссия второй половины — `Begin` (0.0 → 0.50). Оригинал начинает вторую половину конструктором `UsualLogicFrame` (`sub_50C4C0`, `{ДИЗ 0x50C5CE}`), сразу после первой.
        (self.progress)(ProgressTick::Logic(LogicStage::Begin, 0.0));
        // U7: «сколько уже живёт» — {ДИЗ sub_510530/sub_50DD10}: проход реестра `(0x700, 0xFF, 0x3B0000)`, снятый ДО сноса захода (emit 4 на `0x54E25B` раньше emit 1 `UsualLevelEnter`, `0x54E274`, в `sub_54DD60`).
        // При переходе в счёт входят все тела ПРЕДЫДУЩЕЙ карты, которых заход вот-вот сотрёт — так у оригинала, поэтому пересаженные единицы двигают полосу.
        let living_at_spawn_start = i32::try_from(
            entities
                .walk(registry::ANY_KIND, registry::ANY_TEAM, registry::ANY_PLACE)
                .count(),
        )
        .unwrap_or(i32::MAX);
        let restoring = self.restore.is_some();
        // {РЕШ YOLO} Список увозимой техники уходящая карта кладёт рядом с реестром; забирается всегда, чтобы не дожил до чужого захода.
        let carried_transport = crate::level::scene::entities::take_carried_transport();
        crate::logic::kills::with(|kills| {
            // Место события 4 (`sub_579DA0`): у живого оригинала здесь чистился бы список и перечитывалось поколение, но обработчик СПИТ {ВЕЩ}, `begin_level` у порта no-op (счётчики вечны в партии). Дверь — до стёрки и расстановки (шина оригинала шла здесь).
            kills.begin_level(effective_phase, episode_changed);
            if restoring {
                // ≙ чтение сейва `sub_50EC10`: снос ВСЕХ сущностей (`sub_50B960(0x700, 0xFF, ..)`)
                // перед кусками логики. Счётчики убитых, память дверей и записи героев уже взяты
                // из файла ([`crate::logic::saves::apply`]) и не трогаются: записи героев
                // уходящей карты оригинал тоже затирает следом куском сейва.
                let erased = entities.erase_matching(
                    registry::ANY_KIND,
                    registry::ANY_TEAM,
                    registry::ANY_PLACE,
                );
                eprintln!(
                    "kdrport level enter: save load -- {erased} body(ies) of the old scene wiped"
                );
            } else {
                if incoming.is_none() {
                    // Новая игра, `sub_50E530(0)` `{ДИЗ 0x50E530}`: слот 6 спавнера (`sub_54BF90`) получает `sub_48F550("game.type")` — сложность кампании берётся из конфига ЗДЕСЬ, один раз, и очищает список запрещённых уровней. Дальше её читает расстановка из кампании (`sub_549F10`), а не из конфига.
                    let game_type =
                        i32::try_from(self.system_config.int("game.type")).unwrap_or(i32::MAX);
                    crate::logic::campaign::with(|campaign| campaign.begin_new_game(game_type));
                }
                level_enter_sweep(
                    entities,
                    incoming.is_some() && has_grid,
                    kills,
                    &carried_transport,
                );
            }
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
        // Доремастер 1.8: разрушенное живёт только в файле `levels.dat` (секция карты), а его
        // смена эпизода пересоздаёт пустым — как открытые двери `door_memory::kept_open`.
        let episode_forgets = self.assets.game() == crate::core::game_dir::GameKind::PreRemaster18;
        crate::logic::destroyed_memory::begin_level(episode_changed && episode_forgets);
        living_at_spawn_start
    }

    /// Расстановка населения (слот 11 спавнера) и перенос её результата в сцену; без сетки отряд только едет дальше.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn populate_stage(
        &mut self,
        grid: Option<&Grid>,
        entities: &mut registry::Registry<Body>,
        engine_rng: &mut Lehmer,
        entry: CampaignEntry,
        living_at_spawn_start: i32,
        assembly: StaticAssembly,
        video_config: &crate::core::config::VideoConfig,
        parts: &mut PopulationParts,
    ) -> Result<StaticAssembly, GameLoadError> {
        let mut assembly = assembly;
        if let Some(grid) = grid {
            let population =
                self.run_population(grid, entities, engine_rng, entry, living_at_spawn_start);
            assembly =
                self.absorb_population(population, entities, assembly, video_config, parts)?;
        } else if let Some(carried) = self.incoming {
            // Нет сетки для посадки, но отряд — не вина уровня: он едет дальше нерисованным, а не теряется молча (как `population.summary` остаётся `"none"` без ошибки).
            parts.squad = carried.squad.clone();
        }
        Ok(assembly)
    }

    /// Вызов `load_population` под живым синглтоном убитых.
    fn run_population(
        &mut self,
        grid: &Grid,
        entities: &registry::Registry<Body>,
        engine_rng: &mut Lehmer,
        entry: CampaignEntry,
        living_at_spawn_start: i32,
    ) -> PopulationAssembly {
        let assets = self.assets;
        let level_name = self.level_name;
        let effective_phase = entry.effective_phase;
        let incoming = self.incoming;
        let give = self.give;
        let system_config = self.system_config;
        let restore = self.restore;
        let progress = &mut *self.progress;
        let diagnostics = &mut self.diagnostics;
        crate::logic::kills::with(|kills| {
            load_population(PopulationRequest {
                assets,
                level_name,
                grid,
                phase: effective_phase,
                incoming,
                give,
                system_config,
                // Слот 11 спавнера: загрузка уровня; скриптовый проход (слот 12) — позже, из `GameScene::script_spawn`.
                scripted: None,
                rng: engine_rng,
                diagnostics,
                // Тела отряда читаются из живого реестра (`Incoming::carried_bodies` упразднено).
                registry: entities,
                // Счётчики убитых и поимённые вето — из живого синглтона.
                kills,
                // «Сколько уже живёт» (снято выше, до сноса) и приёмник полосы.
                living_at_spawn_start,
                progress,
                restore,
            })
        })
    }

    /// Раскладывает результат расстановки по таблицам сцены, сажает тела в реестр и дописывает население и тени к геометрии.
    fn absorb_population(
        &mut self,
        population: PopulationAssembly,
        entities: &mut registry::Registry<Body>,
        mut assembly: StaticAssembly,
        video_config: &crate::core::config::VideoConfig,
        parts: &mut PopulationParts,
    ) -> Result<StaticAssembly, GameLoadError> {
        let assets = self.assets;
        parts.character_summary = population.summary;
        parts.squad = population.squad;
        let mut pass_placements: Vec<Option<PopulationPlacement>> =
            population.placements.into_iter().map(Some).collect();
        // `PreparedLevel::with_characters` дописывает виды населения к уже имеющимся и смещает `kind`/`held_kind` на их число; `GameScene::prop_kinds` индексирует тот же список, смещение то же — измерено, не принято за ноль.
        let kind_offset = assembly.prepared.character_kinds.len();
        parts.prop_kinds = population.prop_kinds;
        parts.kind_keys = population.kind_keys;
        parts.person_skin_kinds = population.person_skin_kinds;
        if kind_offset > 0 {
            for kind in parts.prop_kinds.values_mut() {
                *kind += kind_offset;
            }
            for kind in parts.kind_keys.values_mut() {
                *kind += kind_offset;
            }
            for kind in parts
                .person_skin_kinds
                .values_mut()
                .flat_map(|kinds| kinds.iter_mut().flatten())
            {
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
        parts.unit_inv = population.unit_inv;
        parts.item_tables = population.item_tables;
        parts.item_sets = population.item_sets;
        parts.level_thresholds = population.level_thresholds;
        parts.alignment_graph = population.alignment;
        parts.panic_table = population.panic_table;
        // Кеш клипов прохода продлевает кеш сцены (док поля).
        for (key, pool) in population.clip_caches.pools {
            parts.clip_caches.pools.insert(key, pool);
        }
        for (key, clip) in population.clip_caches.clips {
            parts.clip_caches.clips.insert(key, clip);
        }
        for (key, species) in population.clip_caches.species {
            parts.clip_caches.species.insert(key, species);
        }
        // Тела садятся по НОМЕРАМ СУЩНОСТЕЙ, номер выдаёт реестр; сцена только что родилась, реестр пуст — номера подряд с единицы, в порядке списка прохода.
        let mut pass_stock = population.trader_stock;
        // YOLO «Транспорт едет с отрядом»: машины без места на этой карте убираются из реестра до посадки.
        for slot in &population.unplaced_vehicles {
            if entities.is_occupied(*slot) {
                // Экипаж такой машины уже стоит на участке пешком (расстановка не нашла ему машину); отцепить, пока запись носителя жива.
                let riders: Vec<usize> = entities
                    .walk(
                        registry::KIND_PEOPLE,
                        registry::ANY_TEAM,
                        registry::PLACE_IN_CARRIER,
                    )
                    .filter(|(_, entry)| entry.payload().carrier() == Some(*slot))
                    .map(|(number, _)| number)
                    .collect();
                for rider in riders {
                    super::bodies::unboard_state(entities, *slot, rider);
                }
                if let Some(id) = entities
                    .payload(*slot)
                    .and_then(|body| body.placement.kept_car)
                {
                    crate::logic::vehicle_memory::with(|memory| memory.forget(id));
                }
                entities.erase(*slot);
            }
        }
        let seated = match population.restored {
            // Из сейва: каждое тело — в СВОЙ номер файла, трупы — в показ сцены.
            Some(restored) => {
                parts.restored_corpses = seat_restored_bodies(
                    entities,
                    restored,
                    pass_placements,
                    population.stance_pools,
                    &pass_drawn,
                );
                BTreeMap::new()
            }
            None => seat_bodies(
                entities,
                &population.entities,
                pass_placements,
                population.stance_pools,
                &pass_drawn,
                &mut pass_stock,
                // Тела отряда садятся В СВОИ слоты живого реестра, население — в дырки.
                &population.preassigned,
            ),
        };
        let placed_anyone = !population.characters.is_empty();
        // Связать каждого бойца отряда с ЕГО телом — номером сущности. Номер приходит с КАРТЫ ПОСАДКИ ([`seat_bodies`] → `seated`): приехавший боец получает прежний слот (тело не пересоздавалось — `{ДИЗ 0x5107C0}` записи не трогает),
        // боец без тела и отряд, сформированный таблицей этой карты, — свежевыданный. Пустой [`PopulationAssembly::squad_member_bodies`] = «привязку не трогать» (деградировавшая загрузка: тела отряда лежат в реестре целыми).
        // ⛔ Прежняя `bind_squad_bodies` снимала номера со ВСЕХ и раздавала заново узкой маской — переприсваивала номера отряду при каждом заходе; у оригинала номер лежит в самой сущности с регистрации (`[ДИЗ 0x516F35: mov [ecx+4], eax]`) и переживает карту.
        for (member, index) in parts
            .squad
            .members
            .iter_mut()
            .zip(population.squad_member_bodies)
        {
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
            match resolve_shadow_material(assets, video_config.shadow_rate, &mut self.diagnostics) {
                Some(material) => {
                    parts.shadow_summary = format!("complex(rate={}s)", material.shadow_rate);
                    assembly.prepared = assembly.prepared.with_character_shadows(material);
                }
                None => parts.shadow_summary = "unresolved".to_owned(),
            }
        }
        Ok(assembly)
    }

    /// Сводка загрузки: диагностики, фолбэки текстур и итоговая строка по уровню.
    pub(super) fn report_load_summary(
        &mut self,
        document: &LevelDocument,
        assembly: &mut StaticAssembly,
        summary: LoadSummary,
    ) {
        let level_name = self.level_name;
        let assets = self.assets;
        let LoadSummary {
            geometry_source,
            lightmap_summary,
            halo_summary,
            particle_summary,
            character_summary,
            shadow_summary,
        } = summary;
        let mut diagnostics = std::mem::take(&mut self.diagnostics);
        // Шесть стадий не выстреливают подряд после загрузки: каждая из восьми фаз объявляется ровно перед своим шагом (`enter_load_stage` выше).
        // Финальный тик «полоса на правом крае диапазона кэша (0.5)» — выше, на настоящем конце первой половины (U7); через трассу он не идёт: `LevelTrace` про фазу `Cache` уже написал, вторая запись дала бы `DuplicateStage` — поэтому полоса и трасса разведены на два канала (`enter_load_stage`).
        diagnostics.append(&mut assembly.diagnostics);
        for diagnostic in diagnostics {
            eprintln!("kdrport level {level_name}: {diagnostic}");
        }
        // Не разрушающе: сессия делит один `Assets` на все уровни, очистка на каждой загрузке скрыла бы это от позднего потребителя всего прогона (корпусный тест сливает один раз, общий итог по картам).
        for (logical, resolved) in assets.texture_fallback_diagnostics() {
            eprintln!("kdrport level {level_name}: texture fallback {logical} -> {resolved}");
        }
        // Размещение, которое порт не читает, — геометрия, которую он не нарисует: сказать, а не оставить сводку похожей на полное покрытие (`LevelDocument::deferred_object_placements`).
        if !document.deferred_object_placements.is_empty() {
            eprintln!(
                "kdrport level {level_name}: {} object placement(s) skipped, trailing records too short for the static prefix",
                document.deferred_object_placements.len()
            );
        }
        eprintln!(
            "kdrport level {level_name}: geometry={geometry_source} lightmap={lightmap_summary} halos={halo_summary} particles={particle_summary} character={character_summary} shadow={shadow_summary} static_repos={} placed_objects={} pieces={} triangles={} materials={} textures={} fallback={} folded={} general_multipass={}",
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
    }

    /// Камера уровня и три трассировочных набора; закрывает запись трассы загрузки.
    pub(super) fn build_camera_and_traces(
        &mut self,
        prepared: &PreparedLevel,
        anim_skip_draws: &[usize],
    ) -> Result<CameraStage, GameLoadError> {
        let level_name = self.level_name;
        let assets = self.assets;
        let system_config = self.system_config;
        // Камера садится не по габаритам уровня, а туда, где оригинал держит её до первого наведения — [`Camera::ENGINE_START_POSE`] (`{ДИЗ} sub_4B0FD0`: глаз `(0,0,0)`, взгляд `+X` и 45° вниз).
        // Это не косметика: заход кончается наведением на выделенного бойца ([`Self::select_on_level_entry`]), а сторону выбирает поиск `sub_4939E0`, берущий азимут из `цель − глаз`; с глазом по габаритам сторона получалась порта
        // («у нас камера показывает героя спереди, в оригинале — со спины»). Габариты нужны камере для дальней плоскости и орбиты (`from_bounds`), поза — `place_at` (сброс на `F` остаётся обзорной рамкой — приём порта).
        let mut camera = Camera::from_bounds(&prepared.bounds);
        camera.place_at(
            self.incoming
                .and_then(|incoming| incoming.camera_pose)
                .unwrap_or(Camera::ENGINE_START_POSE),
        );
        // ≙ `game.camera_speed` (`sub_402CF0` @ `0x402CF0`). `Camera::CAMERA_SPEED_DEFAULT` (`1.0`) — статический инициализатор оригинала `0x6F1008`; тот перезаписывает его значением конфига на первом тике уровня (одноразовая защёлка `byte_6F11BA`) и больше не читает.
        // Порту незачем откладывать чтение до тика, различия не видно: применяется при загрузке — то же единственное значение.
        camera.set_camera_speed(system_config.float("game.camera_speed"));
        // ≙ ленивое чтение `sub_4B12D0` (флаг `0x70E790`, аксессоры `sub_4B1770`/`sub_4B17D0`/`sub_4B1830`): клип-плоскости из `Scripts/camera.txt` (поставочный: near-person 0.1 / near-free 1.0 / far 600; дефолты кода 0.1/1.0/420).
        // Оригинал читает при первом обращении, порт при загрузке сцены — тот же паттерн «прочитано один раз», что у `game.camera_speed`.
        camera.set_clip_planes(crate::level::camera::ClipPlanes::load(assets));
        // Пять независимых деревьев строятся параллельно: каждое читает один и тот же `prepared` и ничего не пишет, порядок треугольников в листьях задаёт сам построитель ([`WorldTrace::build`]) и от потоков не зависит.
        // - игровая трасса (`gameplay_trace_geometry`, чисто CPU, без GPU);
        // - статика линии огня: то же без створок дверей (живая половина — `FireTrace` сцены);
        // - просвет камеры (`camera_clearance_geometry`);
        // - собственный трейс запроса видимости (`vision_trace_geometry`): дверные дроу из него уходят, живую половину несёт [`LevelData::door_vision`];
        // - геометрия под проекцию декалей (следы, кровь, пятна света): своя маска ({ДИЗ sub_4259D0}).
        let mut world_trace = None;
        let mut fire_world_trace = None;
        let mut camera_trace = None;
        let mut vision_world_trace = None;
        let mut decal_trace = None;
        rayon::scope(|scope| {
            scope.spawn(|_| world_trace = Some(gameplay_trace_geometry(prepared)));
            scope
                .spawn(|_| fire_world_trace = Some(fire_trace_geometry(prepared, anim_skip_draws)));
            scope.spawn(|_| camera_trace = Some(camera_clearance_geometry(prepared)));
            scope.spawn(|_| {
                vision_world_trace = Some(vision_trace_geometry(prepared, anim_skip_draws));
            });
            scope.spawn(|_| {
                decal_trace = Some(std::sync::Arc::new(decal_trace_geometry(
                    prepared,
                    anim_skip_draws,
                )));
            });
        });
        let built = "rayon::scope дождался всех деревьев";
        let (world_trace, fire_world_trace, camera_trace, vision_world_trace, decal_trace) = (
            world_trace.expect(built),
            fire_world_trace.expect(built),
            camera_trace.expect(built),
            vision_world_trace.expect(built),
            decal_trace.expect(built),
        );
        eprintln!(
            "kdrport level {level_name}: gameplay_trace_triangles={} vision_trace_triangles={} camera_trace_triangles={}",
            world_trace.triangle_count(),
            vision_world_trace.triangle_count(),
            camera_trace.triangle_count()
        );
        self.load_trace
            .level_leave(true)
            .map_err(GameLoadError::Trace)?;
        Ok(CameraStage {
            camera,
            world_trace,
            fire_world_trace,
            camera_trace,
            vision_world_trace,
            decal_trace,
        })
    }

    /// Таблицы текстов, интерфейс и портреты тел реестра.
    pub(super) fn load_interface_stage(
        &mut self,
        entities: &registry::Registry<Body>,
    ) -> InterfaceStage {
        let level_name = self.level_name;
        let assets = self.assets;
        // Читается до переноса `assets` в сцену.
        let strings = load_string_table(assets);
        // Тем же порядком и по той же причине. Нечитаемый файл — не отказ загрузки: каждая реплика покажет `No such phrase:`, как у оригинала с пустой таблицей.
        let phrases = crate::data::locale::Locale::load(assets).unwrap_or_else(|error| {
            eprintln!(
                "kdrport level {level_name}: no locale.txt, every line will be blank: {error}"
            );
            crate::data::locale::Locale::default()
        });
        // Тем же порядком. Нечитаемый файл — молчащая болтовня, не отказ загрузки.
        let random_phrases = crate::logic::random_phrases::RandomPhrases::load_or_empty(assets);
        let (hud, in_game_screens, mut ui_resources, fonts, forms, cursor_table) =
            load_interface(assets, &strings);
        // Каталог сейвов — до переноса `assets` в сцену.
        let saves_dir = assets.base.join("saves");
        load_portraits(
            assets,
            entities
                .walk(registry::ANY_KIND, registry::ANY_TEAM, registry::ANY_PLACE)
                .map(|(_, entry)| entry.payload().placement()),
            &mut ui_resources,
        );
        InterfaceStage {
            strings,
            phrases,
            random_phrases,
            hud,
            in_game_screens,
            ui_resources,
            fonts,
            forms,
            cursor_table,
            saves_dir,
        }
    }
}

/// Посадка тел, построенных из сейва (`super::population::restore_population`): каждое — в свой
/// номер со своим словом вида, носителем, экипажем, прилавком и стратегией гибели; шина — с рождения,
/// как у [`seat_bodies`]. Возвращает трупы без записи с их фигурами.
fn seat_restored_bodies(
    entities: &mut registry::Registry<Body>,
    restored: super::population::RestoredSeats,
    mut placements: Vec<Option<PopulationPlacement>>,
    mut stance_pools: Vec<Option<BodyPools>>,
    drawn: &[Option<usize>],
) -> Vec<RestoredCorpse> {
    let super::population::RestoredSeats { bodies, corpses } = restored;
    let body_count = bodies.len();
    let mut unknown_driver: Vec<usize> = Vec::new();
    for (index, seat) in bodies.into_iter().enumerate() {
        let Some(placement) = placements.get_mut(index).and_then(Option::take) else {
            continue;
        };
        let word = registry::EntityWord::from_raw(seat.word);
        let mut body = Body {
            placement,
            drawn: drawn.get(index).copied().flatten(),
            drawn_parked: None,
            off_map: false,
            stance_pools: stance_pools.get_mut(index).and_then(Option::take),
            stock: seat.stock,
            death_strategy: seat.death_strategy,
            playing: None,
            bus: observers::ObserverBus::new(),
            carrier: seat.carrier,
            // Водитель — из файла (`sub_582AF0`, [`crate::logic::carrier::CrewStrategy::restore`]); `0` в файле — место пусто.
            crew: (seat.crew_count > 0).then(|| {
                crate::logic::carrier::CrewStrategy::restore(
                    seat.crew_count,
                    seat.crew_driver.filter(|&number| number != 0),
                )
            }),
            player_aboard: seat.player_aboard,
        };
        // Озвучка человека подписана с рождения записи (`sub_57FC30`) — как в [`seat_bodies`].
        if word.kind() == registry::KIND_PEOPLE {
            for event in observers::HUMAN_SOUND_STRATEGY_CODES {
                body.bus.subscribe(ObserverId::HUMAN_SOUND_STRATEGY, event);
            }
        }
        entities.restore_slot(seat.number, word, body);
        if seat.crew_count > 0 && seat.crew_driver.is_none() {
            unknown_driver.push(seat.number);
        }
    }
    // ОТСТУПЛЕНИЕ (сейвы порта без поля водителя, [`crate::logic::saves::SaveBody::crew_driver`]): водитель ищется среди сидящих тем же обходом, что после высадки
    // водителя ([`super::bodies::seat_a_new_driver`]); иначе машина с бойцом за рулём после загрузки такого сейва писала бы `gf_no_driver`. Оригинал водителя пишет всегда.
    for carrier in unknown_driver {
        super::bodies::seat_a_new_driver(entities, carrier);
    }
    corpses
        .into_iter()
        .enumerate()
        .map(|(offset, saved)| {
            let index = body_count + offset;
            RestoredCorpse {
                saved,
                drawn: drawn.get(index).copied().flatten(),
                pools: stance_pools.get_mut(index).and_then(Option::take),
            }
        })
        .collect()
}

impl PopulationParts {
    /// Деградировавшие таблицы: так выглядит сцена без сетки, пока расстановка не заменит их настоящими.
    pub(super) fn degraded() -> Self {
        // Отряд сцены: тот же, что передан (не переформируется, `GameScene::squad`), либо пустой, когда нет сетки, по которой формировать/сажать (уровень с негодной сеткой не теряет отряда, но и не несёт его дальше).
        let squad = Squad::default();
        // `None` без сетки (ничего не расставлено, переоценивать нечего) и при незагрузившемся `unit_inv.txt` (`GameScene::unit_inv`).
        let unit_inv = None;
        // Пусто без сетки: тела, которому держать предмет, тоже нет.
        let item_tables = ItemTables::default();
        // Кеш клипов прохода (наполняется внутри `if let Some(population)` ниже).
        let clip_caches = ClipCaches::default();
        // `item_sets.txt` этого захода — хозяин хранилищ контейнеров и resolver имён наборов для bring-ската живьём.
        let item_sets = ItemSets::default();
        // Пороги уровней; настоящий читается вместе с населением ниже, деградация — единственный порог 0 (у всех уровень 0, повышение не приходит).
        let level_thresholds =
            crate::logic::experience::LevelThresholds::parse(b"0").expect("порог 0 читается");
        // Так же: без тел `hold_model` никто не загружал.
        let prop_kinds: BTreeMap<String, usize> = BTreeMap::new();
        let kind_keys: BTreeMap<String, usize> = BTreeMap::new();
        let person_skin_kinds: BTreeMap<String, [Option<usize>; 6]> = BTreeMap::new();
        // Так же: без сетки нет тела с фракцией или моралью.
        let alignment_graph = alignment::Alignment::default();
        let panic_table = panic::PanicTable::default();
        Self {
            squad,
            unit_inv,
            item_tables,
            clip_caches,
            item_sets,
            level_thresholds,
            prop_kinds,
            kind_keys,
            person_skin_kinds,
            alignment_graph,
            panic_table,
            character_summary: "none".to_owned(),
            shadow_summary: "none".to_owned(),
            restored_corpses: Vec::new(),
        }
    }
}
