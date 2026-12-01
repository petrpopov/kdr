//! Сборка `GameScene` из результатов стадий конструктора: поля собираются в том же порядке, что и раньше, группы без входов — маленькими функциями.

use super::stages::{CameraStage, InterfaceStage, PassStage, PopulationParts, SoundStage};
use crate::level::scene::*;

/// Всё, что стадии загрузки передают сборке сцены.
pub(super) struct SceneParts<'a> {
    pub(super) assets: Rc<Assets>,
    pub(super) level_name: &'a str,
    pub(super) system_config: &'a SystemConfig,
    pub(super) phase: Option<u32>,
    pub(super) incoming: Option<&'a Incoming>,
    pub(super) load_trace: LevelTrace,
    pub(super) document: &'a LevelDocument,
    pub(super) video_config: crate::core::config::VideoConfig,
    pub(super) hidden_movement_checkboxes: u32,
    pub(super) anispeed: f32,
    pub(super) prepared: PreparedLevel,
    pub(super) anim_parts: Box<[AnimatedPart]>,
    pub(super) object_draws: BTreeMap<usize, Vec<usize>>,
    pub(super) door_vision: Box<[Box<[WorldTrace]>]>,
    pub(super) pass: PassStage,
    pub(super) parts: PopulationParts,
    pub(super) sounds: SoundStage,
    pub(super) camera: CameraStage,
    pub(super) interface: InterfaceStage,
    pub(super) entities: registry::Registry<Body>,
    pub(super) engine_rng: Lehmer,
}

impl GameScene {
    /// Собирает сцену из частей стадий; порядок полей литерала — исходный.
    pub(super) fn from_parts(scene_parts: SceneParts<'_>) -> Self {
        let SceneParts {
            assets,
            level_name,
            system_config,
            phase,
            incoming,
            load_trace,
            document,
            video_config,
            hidden_movement_checkboxes,
            anispeed,
            prepared,
            anim_parts,
            object_draws,
            door_vision,
            pass,
            parts,
            sounds,
            camera: camera_stage,
            interface,
            entities,
            engine_rng,
        } = scene_parts;
        let PassStage {
            grid,
            grid_diagnostic,
            sealed_grid,
            level_doors,
            lift_cells,
            lifts,
        } = pass;
        let PopulationParts {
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
            ..
        } = parts;
        let SoundStage {
            sound_schemes,
            logic_sounds,
            effect_table,
        } = sounds;
        let CameraStage {
            camera,
            world_trace,
            fire_world_trace,
            camera_trace,
            vision_world_trace,
            decal_trace,
        } = camera_stage;
        let InterfaceStage {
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
        } = interface;
        Self {
            level: LevelData {
                assets,
                locale2: std::cell::OnceCell::new(),
                tech_shell_radii: std::cell::OnceCell::new(),
                tech_shots: std::cell::OnceCell::new(),
                people_scuba: std::cell::OnceCell::new(),
                vehicle_muzzles: std::cell::OnceCell::new(),
                ranks: std::cell::OnceCell::new(),
                cameras: std::cell::OnceCell::new(),
                bus_routes: bus_routes_of(level_name, document),
                system_config: system_config.clone(),
                name: level_name.to_owned(),
                world_trace,
                fire_world_trace,
                vision_world_trace,
                door_vision,
                load_trace,
                campaign_phase: phase,
                grid_diagnostic,
                unit_inv,
                item_tables,
                item_sets,
                level_thresholds,
                prop_kinds,
                kind_keys,
                population_tables: PopulationTablesCache::default(),
                person_skin_kinds,
                clip_caches,
                panic_table,
                strings,
            },
            world: Self::fresh_world(
                prepared,
                video_config.gamma,
                grid,
                sealed_grid,
                squad,
                entities,
                alignment_graph,
                anispeed,
                engine_rng,
            ),
            rig: Self::fresh_rig(camera, camera_trace),
            input: Self::fresh_input(system_config),
            shell: Self::fresh_shell(saves_dir),
            turn: Self::fresh_turn(hidden_movement_checkboxes),
            outbox: Self::fresh_outbox(),
            sighting: Self::fresh_sighting(),
            overlay: Self::fresh_overlay(system_config),
            debug: Self::fresh_debug(),
            cursor: Self::fresh_cursor(cursor_table),
            objects: Self::fresh_objects(
                level_doors,
                lift_cells,
                lifts,
                anim_parts,
                object_draws,
                document,
            ),
            bus: Self::fresh_bus(),
            movement: Self::fresh_movement(),
            inflight: Self::fresh_inflight(),
            voices: Self::fresh_voices(sound_schemes, logic_sounds),
            audio: Self::fresh_audio(&video_config, document, effect_table, decal_trace),
            destruction: Self::fresh_destruction(),
            ui: Self::fresh_ui(fonts, hud, ui_resources, forms, in_game_screens),
            questions: Self::fresh_questions(),
            journal: Self::fresh_journal(),
            navigation: Self::fresh_navigation(incoming, level_name),
            database: Self::fresh_database(incoming),
            inventory: Self::fresh_inventory(),
            trade: Self::fresh_trade(incoming, unit_inv),
            approaches: Self::fresh_approaches(),
            say: Self::fresh_say(phrases, random_phrases),
            helper_ui: HelperUi::default(),
            messages: Self::fresh_messages(),
        }
    }

    /// Начальное состояние мира: часы нулевые, режим боя поднят до первого пересчёта.
    #[allow(clippy::too_many_arguments)]
    fn fresh_world(
        prepared: PreparedLevel,
        gamma: f32,
        grid: Option<Grid>,
        sealed_grid: Option<SealedGrid>,
        squad: Squad,
        entities: registry::Registry<Body>,
        alignment_graph: alignment::Alignment,
        anispeed: f32,
        engine_rng: Lehmer,
    ) -> World {
        World {
            prepared,
            gpu: None,
            gpu_full_builds: 0,
            gpu_spare: None,
            gpu_error: None,
            floor_visibility: FloorVisibility::default(),
            clock_seconds: 0.0,
            gamma,
            grid,
            sealed_grid,
            squad,
            exit_gathering: None,
            entities,
            // Реестр при сцене, в держатель не сдавался ([`super::entities`]).
            entities_lent_out: false,
            selected: None,
            group: Vec::new(),
            active_item_seen: None,
            squad_introduced: false,
            alignment: alignment_graph,
            anispeed,
            anim_jitter: crate::logic::anim_jitter::AnimJitter::new(
                crate::core::config::registry()
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .float("game.animaquality"),
            ),
            talk_hold: false,
            use_busy_until: 0.0,
            implant_peace_clock: 0.0,
            respawn_crew: Vec::new(),
            last_spawnz: (String::new(), Vec::new()),
            script_kill_queue: Vec::new(),
            script_eliminate_queue: Vec::new(),
            patrol_field: None,
            wave_cache: std::sync::Mutex::default(),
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
        }
    }

    /// Начальное состояние камеры: тактический курсор, без свободного обзора.
    fn fresh_rig(camera: Camera, camera_trace: WorldTrace) -> CameraRig {
        CameraRig {
            trace: camera_trace,
            camera,
            // Тактический курсор — то, с чего стартует тактическая игра; свободная камера просится явно (док поля).
            tactical_cursor: true,
            free_look_enabled: false,
            person_return: None,
            grid_world_extent: None,
            // Ничто пока не действует, `EntityTake` ещё нет.
            takes: Vec::new(),
            damage_takes: Vec::new(),
        }
    }

    /// Начальное состояние ввода: ничего не зажато, чувствительность мыши из настроек.
    fn fresh_input(system_config: &SystemConfig) -> InputState {
        InputState {
            keymap: SceneKeymap::load(),
            pressed: PressedKeys::default(),
            captured: false,
            os_pointer_shown: false,
            double_click: crate::level::double_click::DoubleClick::default(),
            frame_size: (0, 0),
            world_resolution: None,
            ui_scale: 1.0,
            cursor_screen: None,
            mouse: MouseButtons::default(),
            cursor_delta: (0.0, 0.0),
            mouse_sensitivity: system_config.float("system.input.sensitivity"),
            // До первого события клавиши ничего не зажато — как `byte_70DC88` после обнуления DirectInput.
            held_keys: cursor_manager::HeldKeys::default(),
            push_held: false,
        }
    }

    /// Начальное состояние группы «оболочка».
    fn fresh_shell(saves_dir: std::path::PathBuf) -> ShellState {
        ShellState {
            // На кадре построения уровня смены уровня никто не просил.
            pending_level_change: None,
            // Уровень не открывается с поднятым сюжетным роликом; поднимает `movie()`.
            movie: None,
            movie_ui_cache: None,
            // Ролик перед заглушкой поднимает только переход ([`GameScene::defer_behind_transit_film`]).
            transit_departure: None,
            // Ролик заглушки ещё не показывали.
            prefilmed: None,
            // Экран загрузки вешает тот, кто его показывал ([`GameScene::hold_loading_screen`]), после постройки.
            loading_hold: None,
            // На входе ничего не открыто: `sub_465160` строит ребёнка лениво, при первом `M`.
            options: None,
            // Ничего не построено, пока игрок не попросил меню (ленивость `sub_465160`, не оптимизация).
            parked_options: None,
            // Игра идёт; флаг конца поднимает только акт (`wingame`/`loosegame`).
            game_ended: None,
            pending_menu: None,
            // Ставит только переход по скрипту ([`GameScene::arrive_at_named_level`]) на прибывшей сцене.
            autosave_on_quiet: false,
            saves_dir,
        }
    }

    /// Начальное состояние группы «ход».
    fn fresh_turn(hidden_movement_checkboxes: u32) -> TurnState {
        TurnState {
            // До первого хода игрока обходить нечего — пятёрка на конце.
            player_walk: registry::Cursor::end(),
            active_rotation: None,
            sweep_origin: BTreeMap::new(),
            walkers: walkers::WalkerTable::new(),
            walker_orders: BTreeMap::new(),
            move_undo: BTreeMap::new(),
            move_undo_group_seq: 0,
            move_undo_order_seq: 0,
            walker_before_bring: None,
            catching_up: false,
            end_turn_deferred: false,
            counter: 0,
            autoturn: false,
            ring: Self::seat_registered_sides(),
            panic_player: panic::PanicPlayer::new(),
            // Первым кольцо паркуется на ходе игрока, его маска пуста.
            camera_mask: hidden_movement::CameraMask::for_player_turn(),
            hidden_movement_checkboxes,
            last_progress_logged: -1.0,
            stall: StallWatch::default(),
        }
    }

    /// Начальное состояние группы «исходящие события персонажей».
    fn fresh_outbox() -> CharacterOutbox {
        CharacterOutbox {
            stance_pools: Vec::new(),
            facing: BTreeSet::new(),
            shot: None,
            throw: None,
            hit: None,
            stopped: Vec::new(),
        }
    }

    /// Начальное состояние группы «наблюдение».
    fn fresh_sighting() -> Sighting {
        Sighting {
            // Общего гейта тактических слоёв («сетки хексов») нет — она рисуется ВСЕГДА. {ДИЗ} У оригинала ни клавиши, ни выключателя: все 10 мест записи флагов слоёв (`sub_547BB0`) — вход в уровень (`0x50E61B`, `0x50F5E4`),
            // выделение (`0x52700B..0x52C62B`) и `PathShowDrv` (`0x5C0208..0x5C0379`), ни одного из ввода; `sub_522910` форсит `mark_exit_zone`/`mark_lands` в 1, `joint` включается при входе и не гасится.
            // Поле — липкий бит конусной подсистемы (кнопка 9): на входе L отпущена, кнопка не нажата ⇒ выключен ({ВЫВ}; конусов у порта нет, поле моделирует бит `GameForm+40`).
            zones_sticky: false,
            // Пусто на каждую загрузку: оригинал сбрасывает память «видели» там же (`sub_555550` из `sub_50E610`).
            ever_seen: std::collections::HashSet::new(),
            drawn_marks: std::collections::HashSet::new(),
            fresh_sightings: std::collections::HashSet::new(),
            cells_stale: false,
            // Список значков пуст на каждую загрузку: у оригинала его чистит событие спавнера 4 (`sub_5705C0` → `sub_4646D0`), восстанавливает ctor формы из ключей матрицы (`sub_55DD70`), там же сброшенных.
            enemy_icon_roster: Vec::new(),
            // Список взломанной техники пуст на каждую загрузку: чистит то же событие спавнера 4 (`sub_570D30` → `sub_4646D0`), восстанавливает ТОЛЬКО сейв (`sub_56D630`); на новом уровне роботов «игрока» нет (событие 3 шлёт только смена команды).
            hack_vehicle_roster: Vec::new(),
            seen_danger: SeenDanger { live: 0, pin: None },
            squad_hostiles: Vec::new(),
        }
    }

    /// Начальное состояние группы «оверлей сетки».
    fn fresh_overlay(system_config: &SystemConfig) -> GridOverlay {
        GridOverlay {
            // `game.mark_path` / `game.mark_wave_front` — единственные из четырёх, которые конфиг может заглушить.
            marks_path: system_config.flag("game.mark_path"),
            marks_wave_front: system_config.flag("game.mark_wave_front"),
            // Выключено, как у оригинала (док поля); флаг просит большего.
            path_preview: false,
            cache: None,
            dirty: true,
            anchored: None,
        }
    }

    /// Начальное состояние группы «отладочные флаги».
    fn fresh_debug() -> DebugFlags {
        DebugFlags {
            // ⛔ Засеивается из РЕЕСТРА, намеренно не из `system_config` — они обычно различаются: поле — «что реестр сказал последним», не «на чём идёт уровень»; `refresh_live_settings` пишет поле сцены, только когда реестр УХОДИТ от этой базы.
            // Из `system_config` сломало бы всех, кто грузит уровень с явным конфигом (каждая съёмка и тест): первый тик увидел бы различие, которого игрок не вносил, и заменил закреплённые настройки профилем разработчика.
            live_settings: LiveSettings::observed(),
            // Та же база, что у `live_settings`: реестр, а не `system_config`.
            registry_seen: crate::core::config::registry_snapshot(),
            // Стартует `false` независимо от желаемого: `-possess-any` через этот конструктор потребовал бы параметра во все СЕМЬ загрузчиков ради значения, которое есть только у вызывающего [`Self::load_debug`] (`shell::app::route_scene`).
            // [`Self::set_possess_any`] — тот же шов «построить простым, переопределить после», что [`Self::set_clock_seconds`]/[`Self::set_gamma`]; [`Self::load_debug`] зовёт его сразу после построения.
            possess_any: false,
            selection_diagnostics: true,
            refused_selection_diagnostics: BTreeSet::new(),
            god_teams: HashSet::new(),
            god_bodies: HashSet::new(),
            native_health_max: BTreeMap::new(),
            ap_cheat: false,
            console: console::Console::new(),
            scene_dump_requested: None,
        }
    }

    /// Начальное состояние группы «курсор».
    fn fresh_cursor(cursor_table: crate::logic::cursors::CursorTable) -> CursorState {
        CursorState {
            body_scratch: Vec::new(),
            object_scratch: Vec::new(),
            pick: None,
            pick_dirty: true,
            table: cursor_table,
            // Клик `NullCursorMgr` — `nullsub_1` (док поля).
            manager: CursorManager::Null,
        }
    }

    /// Начальное состояние группы «мировые объекты».
    fn fresh_objects(
        level_doors: doors::Doors,
        lift_cells: doors::LiftCells,
        lifts: BTreeMap<String, doors::Door>,
        anim_parts: Box<[AnimatedPart]>,
        object_draws: BTreeMap<usize, Vec<usize>>,
        document: &LevelDocument,
    ) -> WorldObjects {
        WorldObjects {
            lift_riders: Vec::new(),
            doors: level_doors,
            lift_cells,
            lifts,
            anim_parts,
            object_draws,
            level: objects::LevelObjects::from_document(document),
            drops: crate::logic::death::WorldDrops::new(),
            // На свежей карте трупов нет; дом живёт одну карту, как сцена.
            corpses: crate::logic::death::Corpses::new(),
        }
    }

    /// Начальное состояние группы «шина событий».
    fn fresh_bus() -> EventBus {
        EventBus {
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
            irreversible_events: 0,
            death_strategies_run: 0,
            death_notice_after_strategies: None,
        }
    }

    /// Начальное состояние группы «движение».
    fn fresh_movement() -> MovementState {
        MovementState {
            active: Vec::new(),
            sighting_interrupts: BTreeMap::new(),
            point_interruptions: BTreeSet::new(),
            reaction: None,
            script_tickets: BTreeMap::new(),
            next_script_ticket: 1,
            first_phrase: None,
            group_walkers: Vec::new(),
            group_members: Vec::new(),
            group_halt: false,
        }
    }

    /// Начальное состояние группы «бой в полёте».
    fn fresh_inflight() -> CombatInFlight {
        CombatInFlight {
            shot: None,
            throws: Vec::new(),
            shields: Default::default(),
            cameras: Default::default(),
            shield_arrivals: Vec::new(),
            grenade_physics: None,
            last_blast: None,
            scatter_picks: 0,
            last_throw_distance: None,
            last_flight: None,
            arrivals_live: None,
            strike_aim: None,
            brawl_presentation_hidden: false,
            last_shot_from_rear: None,
            line_refusals: Vec::new(),
            machine_ammo: std::collections::BTreeMap::new(),
            dismounted: std::collections::BTreeSet::new(),
            no_driver: std::collections::BTreeSet::new(),
            muzzle_cycles: std::cell::RefCell::new(std::collections::BTreeMap::new()),
            posed_mesh_seam: std::collections::BTreeMap::new(),
        }
    }

    /// Начальное состояние группы «голоса».
    fn fresh_voices(
        sound_schemes: sound::SoundSchemes,
        logic_sounds: crate::logic::logic_sounds::LogicSounds,
    ) -> Voices {
        Voices {
            // Наблюдатели звука строятся на каждое тело заново (композит `sub_57EBA0` живёт на сущности): память пуста на каждую загрузку.
            vis_memory: std::collections::BTreeMap::new(),
            shoot_state: std::collections::BTreeMap::new(),
            schemes: sound_schemes,
            logic_sounds,
            chatter_rng: crate::logic::rng::CrtRand::new(1),
            chatter_pools: std::collections::BTreeMap::new(),
            pending_sightings: std::collections::VecDeque::new(),
        }
    }

    /// Начальное состояние группы «звук».
    fn fresh_audio(
        video_config: &crate::core::config::VideoConfig,
        document: &LevelDocument,
        effect_table: EffectTable,
        decal_trace: std::sync::Arc<WorldTrace>,
    ) -> AudioOut {
        let mut effects = effects::EffectManager::new(video_config.effects_quality);
        // Геометрия под проекцию декалей событийных эффектов ({ДИЗ sub_424360}): без неё декаль остаётся плоским квадом на земле.
        effects.set_decal_geometry(decal_trace);
        AudioOut {
            sound: sound::SoundBridge::default(),
            // Плеер музыки пуст до `start_level_music` в хвосте загрузки: там читаются Themes.txt, эпизод и `system.sound.themes`.
            music: crate::logic::music::MusicDirector::new(),
            // Менеджер видит тот же глобальный множитель качества эффектов, что статические партикли уровня (`sub_49B820`, поле `+24`): взрыв на «низком качестве» редеет как костёр на карте.
            effects,
            // Разобранные источники звука карты. Активация уровня — НИЖЕ, в самом конце загрузки, как шаг 4 `sub_402990`.
            sound_placements: document.sound_placements.clone(),
            sounds: LevelSounds::default(),
            effect_table,
        }
    }

    /// Начальное состояние группы «разрушение».
    fn fresh_destruction() -> Destruction {
        Destruction {
            debris: Vec::new(),
            shards: Vec::new(),
            object_traces: BTreeMap::new(),
            cursor_traces: BTreeMap::new(),
            // Лежащих предметов при загрузке нет — ни видов, ни бросков.
            scattered_looks: BTreeMap::new(),
            scattered_kinds: BTreeMap::new(),
            tracer_kinds: BTreeMap::new(),
        }
    }

    /// Начальное состояние группы «интерфейс».
    fn fresh_ui(
        fonts: crate::model::font_mgr::FontMgr,
        hud: Option<crate::level::hud::Hud>,
        ui_resources: crate::level::ui::UiResources,
        forms: crate::logic::hidden_movement_screen::FormMgr,
        in_game_screens: BTreeMap<String, crate::logic::interface::Screen>,
    ) -> UiRoot {
        UiRoot {
            fonts,
            hud,
            resources: ui_resources,
            screens: crate::logic::screens::Screens::new(),
            forms,
            // Катсцены на входе нет — `dword_711688` в BSS, то есть ноль.
            scene_mode: crate::logic::script_scene::ScriptSceneMode::new(),
            cutscene_skip: false,
            cutscene_fade: 0.0,
            scene_mode_size: (
                crate::logic::interface::BASE_WIDTH,
                crate::logic::interface::BASE_HEIGHT,
            ),
            in_game_screens,
            screen_page: 0,
            armed_screen_button: None,
            widget_sounds: crate::shell::scenes::WidgetSoundPlayer::default(),
            description_item: None,
            description_trait: None,
            description_return: None,
            hero_info_return: None,
            scroll_hold: None,
            ground_hold: None,
            wheel_carry: None,
            journal_sign: None,
            stats: StatsOverlay::from_registry(),
            map_banner: MapBanner::default(),
            object_labels: None,
        }
    }

    /// Начальное состояние группы «вопросы».
    fn fresh_questions() -> Questions {
        Questions {
            menu: None,
            exit: None,
            recruit: None,
            dismiss: None,
            implant: None,
            bring: None,
        }
    }

    /// Начальное состояние группы «дневник».
    fn fresh_journal() -> JournalUi {
        JournalUi {
            theme: 0,
            entry: 0,
            news_cursor: 0,
            // Дневник открывается в режиме показа: редактор прячет конструктор (`sub_46F210`), сам его никто не открывает.
            editor: None,
            editor_text: String::new(),
            question: None,
            stamp: 0,
            poll_due: 0.0,
        }
    }

    /// Начальное состояние группы «навигация».
    fn fresh_navigation(incoming: Option<&Incoming>, level_name: &str) -> Navigation {
        Navigation {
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
        }
    }

    /// Начальное состояние группы «база данных».
    fn fresh_database(incoming: Option<&Incoming>) -> Database {
        Database {
            hot_line_key: String::new(),
            hot_line_table: None,
            handbook: incoming
                .as_ref()
                .and_then(|incoming| incoming.handbook.clone())
                .unwrap_or_default(),
            page: 0,
            cursor: [(0, 0); 4],
            catalog: None,
            stamp: 0,
            seen: 0,
            banner: None,
            activated: false,
        }
    }

    /// Начальное состояние группы «инвентарь».
    fn fresh_inventory() -> InventoryUi {
        InventoryUi {
            slot_table: None,
            held: None,
            outside: None,
            // Память пуста до первого открытия экрана — состояние, которое оставляет `SlotStrategy::Fill`.
            cells: crate::logic::slot_view::CellMemory::new(),
            // Свежий leveluper без прибавок: `sub_58AA00` обнуляет `this+12..+40`.
            leveluper_temps: [0; crate::logic::levelup::TRAIT_COUNT],
            icon_interest: crate::logic::slot_view::IconInterest::new(),
            storebox: None,
            storebox_open: false,
            ground_scroll: crate::level::scene::ui::ground_scroll::GroundScroll::default(),
        }
    }

    /// Начальное состояние группы «торговля».
    ///
    /// Кошелёк первой загрузки — `start_money` и `money` из `unit_inv.txt` (`{ДИЗ 0x5322F5}` →
    /// `dword_703F60`, `{ДИЗ 0x5322B8}` → `byte_703F5C`; образ 100 и «счёт включён»), их читает
    /// синглтон `sub_52BAD0`. Файл не прочитан — значения образа.
    pub(in crate::level::scene) fn fresh_trade(
        incoming: Option<&Incoming>,
        unit_inv: Option<crate::logic::unit_inv::UnitInv>,
    ) -> TradeUi {
        let extra = unit_inv.map_or(crate::logic::unit_inv::UnitInvExtra::IMAGE, |inv| inv.extra);
        TradeUi {
            cells: crate::logic::slot_view::CellMemory::new(),
            purse: incoming
                .as_ref()
                .and_then(|incoming| incoming.purse)
                .unwrap_or_else(|| {
                    crate::logic::trade::Purse::with_switch(extra.start_money, extra.money)
                }),
            slot_table: None,
            trader_table: None,
            counter: Vec::new(),
            selected: 0,
            // До первого клика по торговцу партнёра нет — состояние «открывать экран торговли не с кем», не пустое значение по умолчанию.
            with: None,
            pending: None,
            ground_scroll: crate::level::scene::ui::ground_scroll::GroundScroll::default(),
        }
    }

    /// Начальное состояние группы «подходы».
    fn fresh_approaches() -> PendingApproaches {
        PendingApproaches {
            use_: None,
            hack: None,
            treatment: None,
            shipment: None,
            object: None,
            door_chain: None,
        }
    }

    /// Начальное состояние группы «реплики».
    fn fresh_say(
        phrases: crate::data::locale::Locale,
        random_phrases: crate::logic::random_phrases::RandomPhrases,
    ) -> SayState {
        SayState {
            phrases,
            // До первого `say` окна нет: состояние «очередь актов идёт своим ходом».
            window: None,
            random_phrases,
            screen_before: crate::logic::screens::GameScreenState::None,
        }
    }

    /// Начальное состояние группы «лента сообщений».
    fn fresh_messages() -> MessageLog {
        MessageLog {
            lines: Vec::new(),
            scroll: 0,
            // Конструктор `sub_463200` оставляет ленту утопленной (`f24 = f22`); поднятие на пол-окна делает первый пост уровня (`sub_56E350`).
            extent: MessageExtent::Hidden,
            extent_anim: 0.0,
            arrow_hover: None,
        }
    }
}

/// Маршруты автобусов `.bsp` ≙ ветка вида 0 `sub_4A57D0` при загрузке: куски в клетках, ключ —
/// имя пути (карта `+2180`). Пути вида `!= 0` (сплайны контрольных точек, `+2188`) не нужны никому.
fn bus_routes_of(
    level_name: &str,
    document: &LevelDocument,
) -> BTreeMap<String, Vec<Vec<(i32, i32)>>> {
    let mut routes = BTreeMap::new();
    for route in document.routes.iter().filter(|route| route.kind == 0) {
        let chunks = route.cells_by_chunk(crate::logic::hex::world_to_hex_coords);
        eprintln!(
            "kdrport level {level_name}: LVLSPL {} -- {} chunk(s), cells {:?}",
            route.name,
            chunks.len(),
            chunks.iter().map(Vec::len).collect::<Vec<_>>()
        );
        routes.insert(route.name.clone(), chunks);
    }
    routes
}
