//! Загрузка уровня: узловые и отладочные загрузчики, применение сохранённого состояния, снимок сцены.

use crate::level::scene::*;

impl GameScene {
    /// Canvas diagnostics deliberately remain usable even if no GPU scene was ever created.
    ///
    /// `system_config` is carried on the resulting [`DiagnosticScene`] so its own "back to the main
    /// menu" handler can hand the SAME settings on to [`MenuScene::open`] rather than losing them --
    /// see [`GameScene::system_config`]'s own field doc for why this value must never be re-read off
    /// disk mid-session.
    pub fn diagnostic_node(
        assets: Rc<Assets>,
        message: impl Into<String>,
        system_config: SystemConfig,
    ) -> SceneNode {
        SceneNode::Canvas(Box::new(DiagnosticScene {
            assets,
            message: message.into(),
            system_config,
        }))
    }

    /// Converts a direct load failure into the required Canvas error scene.
    pub fn load_node(
        assets: Rc<Assets>,
        level_name: &str,
        system_config: &SystemConfig,
    ) -> SceneNode {
        Self::load_node_debug(assets, level_name, &DebugOptions::default(), system_config)
    }

    /// [`Self::load_node`] plus the `-pose x,y,z,yawDeg,pitchDeg` command-line override
    /// ([`crate::core::cli::LaunchOptions::pose`]).
    ///
    /// Exists so a live run can be framed identically to an offscreen capture or to a screenshot
    /// of the original: comparing "about the same place" is what made a whole round of
    /// window-brightness analysis measure two different surfaces.
    pub fn load_node_posed(
        assets: Rc<Assets>,
        level_name: &str,
        pose: Option<[f32; 5]>,
        system_config: &SystemConfig,
    ) -> SceneNode {
        Self::load_node_debug(
            assets,
            level_name,
            &DebugOptions {
                pose,
                ..DebugOptions::default()
            },
            system_config,
        )
    }

    /// [`Self::load_node_posed`] plus every OTHER debug override [`DebugOptions`] carries -- a
    /// thin `SceneNode`-wrapping shell over [`Self::load_debug`]; see that method for the actual
    /// override logic and for a way to inspect the result in tests.
    pub fn load_node_debug(
        assets: Rc<Assets>,
        level_name: &str,
        options: &DebugOptions,
        system_config: &SystemConfig,
    ) -> SceneNode {
        Self::load_node_debug_with_progress(
            assets,
            level_name,
            options,
            system_config,
            &mut ignore_load_progress,
        )
    }

    /// [`Self::load_node_debug`] с живой загрузочной полосой — точка, через которую экран загрузки
    /// подключён к рантайму.
    ///
    /// **Единственный её вызывающий — `shell::loading_screen::LoadingScene::tick`**, и это
    /// намеренно: экран обязан рисоваться и презентоваться на каждой эмиссии, а поверхность
    /// приходит в сцену только внутри `tick`/`on_event` (`skin_ui::scene::Presenter`). Оба пути
    /// входа порта — кнопка «Новая» (`shell::scenes`) и флаг `-level` (`shell::app::route_scene`) —
    /// переключают на эту сцену, а не зовут загрузчик сами.
    ///
    /// Отдельная функция, а не лишний параметр у [`Self::load_node_debug`], ровно по той же
    /// причине, по которой существует [`DebugOptions`]: у всех четырёх обёрток уже по четыре
    /// позиционных аргумента, и пятым `&mut` любой существующий вызывающий смог бы промахнуться
    /// молча. Дефолт остаётся no-op, поэтому корпус, оракл и примеры не знают об экране вовсе.
    pub fn load_node_debug_with_progress(
        assets: Rc<Assets>,
        level_name: &str,
        options: &DebugOptions,
        system_config: &SystemConfig,
        progress: LoadProgressSink<'_>,
    ) -> SceneNode {
        match Self::load_debug_with_progress(
            assets.clone(),
            level_name,
            options,
            system_config,
            progress,
        ) {
            Ok(scene) => SceneNode::Gpu(Box::new(scene)),
            Err(error) => Self::diagnostic_node(assets, error.to_string(), system_config.clone()),
        }
    }

    /// [`Self::load`] plus every debug/capture override [`DebugOptions`] bundles
    /// (`-pose`/`-entry`/`-phase`/`-possess-any`), returning the concrete scene rather than an
    /// opaque `SceneNode` so a caller (in practice, a test) can inspect the resulting camera,
    /// [`Self::campaign_phase`] and [`Self::possess_any`] directly. [`Self::load_node_debug`] is
    /// exactly this wrapped for the shell.
    ///
    /// `options.pose` wins over `options.entry` when both are given: `-pose` is the flag that
    /// guarantees an exact reproducible frame, `-entry` only an approximate one aimed at a
    /// crossing point. `options.possess_any` is applied through [`Self::set_possess_any`] right
    /// after construction -- that setter's own doc explains why this is a post-construction
    /// override rather than a constructor field.
    ///
    /// review: this ONE `&DebugOptions` parameter replaced a `load_debug`/
    /// `load_debug_with_possession` TWIN-FUNCTION pair (and the matching `load_node_debug` pair)
    /// that M5.4's own `-possess-any` flag had introduced -- each already six positional
    /// parameters deep, the last a bare `bool` a call site could trivially pass in the wrong
    /// position. [`DebugOptions`]'s own doc has the rest of the reasoning; the point of THIS
    /// signature specifically is that M5.5's own next debug flag adds a [`DebugOptions`] field,
    /// not a THIRD twin function.
    ///
    /// `system_config` is a SEPARATE parameter rather than a [`DebugOptions`] field on purpose:
    /// [`DebugOptions::default`] means "no override", but [`SystemConfig::default`] is a real,
    /// meaningful value (every key at its registered default) that a caller must choose
    /// deliberately -- folding it into `DebugOptions` would let a caller forget it silently instead
    /// of having to pass something. This is the real game's ONLY entry point that resolves
    /// `system.cfg`-gated behaviour against the actual file (`shell::app::route_scene`'s own call,
    /// carrying what `shell::app::run` read once at process start).
    pub fn load_debug(
        assets: Rc<Assets>,
        level_name: &str,
        options: &DebugOptions,
        system_config: &SystemConfig,
    ) -> Result<Self, GameLoadError> {
        Self::load_debug_with_progress(
            assets,
            level_name,
            options,
            system_config,
            &mut ignore_load_progress,
        )
    }

    /// [`Self::load_debug`] с приёмником загрузочной полосы — см. [`LoadProgressSink`] и
    /// [`Self::load_node_debug_with_progress`].
    pub fn load_debug_with_progress(
        assets: Rc<Assets>,
        level_name: &str,
        options: &DebugOptions,
        system_config: &SystemConfig,
        progress: LoadProgressSink<'_>,
    ) -> Result<Self, GameLoadError> {
        // Not `Self::load_with_phase` (which every OTHER public loader goes through): `-give`
        // has to reach [`load_population`] itself -- see [`DebugOptions::give`]'s own doc
        // for why it cannot be applied post-construction the way `pose`/`entry`/`possess_any`
        // are below -- and [`load_with_phase`]'s own public signature is not this flag's to grow
        // (`DebugOptions`'s own doc: exactly the twin-function trap this struct exists to avoid).
        let level_bytes = assets
            .level_bytes(level_name)
            .map_err(GameLoadError::Asset)?;
        let mut load_trace = LevelTrace::default();
        let mut scene = Self::load_from_bytes_with_trace_and_phase_and_incoming(
            assets,
            level_name,
            &level_bytes,
            &mut load_trace,
            options.phase,
            None,
            options.give.as_deref(),
            system_config,
            progress,
        )?;
        scene.apply_debug_options(level_name, options);
        Ok(scene)
    }

    /// Загрузка уровня ИЗ СЕЙВА — порт-эквивалент тракта
    /// `LoadingMenu (47A1F0)` проекта `docs/superpowers/specs/2026-09-20-saves-design.md`
    /// §1.4/§5: экран-менеджер сносит уровень целиком и строит его ОБЫЧНЫМ входом, затем
    /// куски перезаписывают состояние. Три шага, и порядок в них несущий:
    ///
    /// 1. [`crate::logic::saves::apply`] — сце́нско-независимые синглтоны (кампания, живое
    ///    PoL, убитые, память дверей) ДО построения: свежая расстановка обязана пройти вето
    ///    от восстановленных списков убитых и получить восстановленную память дверей
    ///    (§2.3 «порядок применения»);
    /// 2. обычная постройка уровня с [`Incoming`] из сейва (кошелёк/справочник/реестр карт/
    ///    генератор/камера/отряд) — тот же struct, что везёт их между картами (§5 «вторая
    ///    точка построения»);
    /// 3. [`Self::apply_loaded`] — перезапись живых состояний поверх свежей сборки
    ///    (≙ `sub_50FC80` «прогрузка тел с полосой» идёт за сборкой уровня).
    ///
    /// Уровень — [`SaveData::header`]`::level` (у оригинала лоад продолжается на карте, где
    /// сохранялись). Дебаг-оверрайды применяются те же, что у [`Self::load_debug_with_progress`].
    pub fn load_saved_debug_with_progress(
        assets: Rc<Assets>,
        save: &crate::logic::saves::SaveData,
        options: &DebugOptions,
        system_config: &SystemConfig,
        progress: LoadProgressSink<'_>,
    ) -> Result<Self, GameLoadError> {
        crate::logic::saves::apply(save, &assets).map_err(GameLoadError::Save)?;
        let level_name = save.header.level.clone();
        let level_bytes = assets
            .level_bytes(&level_name)
            .map_err(GameLoadError::Asset)?;
        let mut load_trace = LevelTrace::default();
        let mut scene = Self::load_from_bytes_with_trace_and_phase_and_incoming(
            assets,
            &level_name,
            &level_bytes,
            &mut load_trace,
            options.phase,
            Some(Incoming::from_save(save)),
            options.give.as_deref(),
            system_config,
            progress,
        )?;
        // Обиды фракций: построение уровня выше — событие 4 спавнера (`[ДИЗ 0x54E25B]`),
        // оно стёрло рантайм-контейнеры (`sub_575CD0`). У оригинала хвост лоада
        // (`sub_5744A0`) перезаписывает кусок `logic_enemy_detector` ПОВЕРХ этого, и обиды
        // из файла переживают загрузку. Порт применяет куски ДО построения (§2.3 проекта
        // сейвов — вето убитых), поэтому только ЭТУ половину возвращает на место здесь,
        // сразу за построением: кампанию целиком не трогаем, она уже пересчитала
        // эпизод/фазу/выходы из `levels.txt`.
        if let Some(saved) = &save.campaign {
            crate::logic::campaign::with(|live| {
                live.apply_saved_enemy_detector(&saved.enemy_detector);
            });
        }
        scene.apply_loaded(save);
        scene.apply_debug_options(&level_name, options);
        Ok(scene)
    }

    /// [`Self::load_saved_debug_with_progress`], обёрнутая в [`SceneNode`] — точка, через
    /// которую лоад из сейва подключён к экрану загрузки (⟙ [`Self::load_node_debug_with_progress`]
    /// для обычного входа). Отказ — диагностический Canvas-экран, не паника: «Wrong save
    /// version»-класс обязан оставлять процесс живым.
    pub fn load_saved_node_debug_with_progress(
        assets: Rc<Assets>,
        save: &crate::logic::saves::SaveData,
        options: &DebugOptions,
        system_config: &SystemConfig,
        progress: LoadProgressSink<'_>,
    ) -> SceneNode {
        match Self::load_saved_debug_with_progress(
            assets.clone(),
            save,
            options,
            system_config,
            progress,
        ) {
            Ok(scene) => SceneNode::Gpu(Box::new(scene)),
            Err(error) => Self::diagnostic_node(assets, error.to_string(), system_config.clone()),
        }
    }

    /// Хвост [`Self::load_debug_with_progress`] и
    /// [`Self::load_saved_debug_with_progress`]: пост-строительные оверрайды
    /// `-possess-any`/`-sandbox`/`-seedanger`/`-autoturn`/`-freelook`/`-path-preview` и
    /// выбор между `-pose` и `-entry`. Вынесен, чтобы у загрузки из сейва он был ТЕМ ЖЕ
    /// кодом, а не его копией.
    pub(in crate::level::scene) fn apply_debug_options(
        &mut self,
        level_name: &str,
        options: &DebugOptions,
    ) {
        self.set_possess_any(options.possess_any);
        // `-freelook`: the only place free-look can ever be switched on. Without it the scene
        // stays on its tactical cursor for the whole session and the mouse never grabs the camera.
        self.free_look_enabled = options.free_look;
        if options.free_look {
            self.tactical_cursor = false;
            eprintln!(
                "kdr level {level_name}: -freelook: mouse grabs the camera, `T` switches back to \
                 the tactical cursor"
            );
        }
        // `-path-preview`: the only place the port's own hover route preview can ever be switched
        // on. Without it layer 0 answers exactly what `PathShowDrv` answers -- the route of the
        // body that is walking, and nothing while nobody is (`Self::path_preview`'s own doc).
        if options.path_preview {
            self.set_path_preview(true);
            eprintln!(
                "kdr level {level_name}: -path-preview: the route to the hex under the cursor is \
                 drawn in path_grid -- a DEBUG option of the port, the original draws no such thing"
            );
        }
        if options.sandbox {
            // Pin, do not merely set: `refresh_combat_mode` re-asks vision at the start of every
            // turn and at the end of every walk, so anything short of the override would flip back
            // the first time an enemy came into view.
            self.debug_pin_combat_mode(Some(false));
            eprintln!(
                "kdr level {level_name}: -sandbox: combat mode PINNED off -- move points are not \
                 spent and the turn stays with the player"
            );
        }
        if let Some(danger) = options.seen_danger {
            // The music player's danger input, pinned for the session (≙
            // `-sandbox` for the combat flag).
            self.pin_seen_danger(Some(danger));
        }
        if options.autoturn {
            self.autoturn = true;
            eprintln!(
                "kdr level {level_name}: -autoturn: the player's turn is handed straight back to \
                 the ring, so the AI sides play on their own"
            );
        }
        if let Some(phase) = options.phase {
            eprintln!(
                "kdr level {level_name}: -phase {phase}: population resolved against this \
                 phase, plus the level-load defaults (M4.6)"
            );
        }
        if let Some(pose) = options.pose {
            self.set_camera_pose(pose);
        } else if let Some(entry) = options.entry {
            if let Err(message) = self.aim_camera_at_entry(entry) {
                eprintln!("kdr level {level_name}: {message}");
            }
        }
    }

    /// Снять ПОЛНЫЙ сейв ([`crate::logic::saves::SaveData`] со всеми
    /// кусками — тела, кошелёк, справочник, реестр карт, убитые, двери, фазы дверей,
    /// камера, прилавок, кольцо, отряд, генератор, пол).
    ///
    /// §A2 аудита 2026-09-28: гейт «мир осел» (шесть условий покоя) БЫЛ ПОРТОВЫМ
    /// ИЗОБРЕТЕНИЕМ и СНЯТ. У оригинала тракт квиксейва [ПСК `sub_465200`] не содержит
    /// ни одной проверки: запись (`sub_50EC10`) исполняется из модального состояния
    /// экрана, в котором мир не тикает (`FormMgr::pump` не зовёт кадровую `GameForm`).
    /// Эффективная модальность у порта — заморозка в [`Self::tick`] при открытом
    /// внутриигровом меню (`self.options.is_some()`): сохранение из меню всегда снимает
    /// СТОЯЩИЙ мир. Отказ остался один: кампании в этом потоке нет.
    ///
    /// # Errors
    /// [`crate::logic::saves::CaptureError::NoCampaign`] — в этом потоке кампания не
    /// поднята.
    pub fn snapshot(
        &self,
    ) -> Result<crate::logic::saves::SaveData, crate::logic::saves::CaptureError> {
        use crate::logic::saves::{
            SaveBody, SaveCamera, SaveData, SaveDepot, SaveHeader, SaveLevels, SaveRng,
            SAVE_FORMAT_VERSION, SAVE_MAGIC,
        };

        let campaign = crate::logic::campaign::peek(crate::logic::campaign::Campaign::saved)
            .ok_or(crate::logic::saves::CaptureError::NoCampaign)?;
        let pol =
            crate::logic::pol::runtime::peek(crate::logic::pol::runtime::PolRuntime::snapshot)
                .ok_or(crate::logic::saves::CaptureError::NoCampaign)?;

        // §A2(в) ≙ секция `logic_objects_mgr` (`sub_57A810` пишет, `sub_524280`
        // ставит): открытые DynObject-наборы — байтом фазы. Байт = «открыто»: флаг
        // состояния (`Door::open`) ИЛИ фаза за половиной (у `sub_522C10` оригинала
        // читается фаза; флаг добавлен потому, что форс-открытие взрывом у порта фазу
        // не анимирует — иначе дверь, снесённую взрывом, лоад запер бы обратно).
        // Закрытые не пишутся: свежая сборка строит все двери запертыми.
        let clock = self.clock_seconds;
        let door_phases: Vec<(String, u8)> = self
            .doors
            .cells()
            .names()
            .filter(|name| {
                self.doors.get(name).is_some_and(|door| door.open)
                    || self
                        .doors
                        .phase(name, clock)
                        .is_some_and(|phase| phase > 0.5)
            })
            .map(|name| (name.to_owned(), 1))
            .collect();

        // Кусок `logic_entities`: все живые записи реестра, номер слота — адрес.
        let entities: Vec<SaveBody> = self
            .entities
            .walk(registry::ANY_KIND, registry::ANY_TEAM, registry::ANY_PLACE)
            .map(|(number, entry)| {
                let body = entry.payload();
                SaveBody {
                    number,
                    word: entry.word().raw(),
                    placement: body.placement().clone(),
                    carrier: body.carrier,
                    player_aboard: body.player_aboard,
                    crew_count: body.crew_count(),
                    stock: body.stock.clone(),
                    death_strategy: body.death_strategy,
                }
            })
            .collect();
        let (integer_state, real_state) = self.rng.states();
        Ok(SaveData {
            header: SaveHeader {
                magic: SAVE_MAGIC,
                format_version: SAVE_FORMAT_VERSION,
                // Уровень — СО СЦЕНЫ (§2.4): ключ секций дверей/убитых, где сохранялись.
                level: self.level_name.clone(),
                episode: campaign.episode,
                phase: campaign.phase,
                unix_time: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|elapsed| elapsed.as_secs())
                    .unwrap_or_default(),
            },
            campaign: Some(campaign),
            pol: Some(pol),
            purse: Some(self.purse.saved()),
            handbook: Some(self.handbook.saved()),
            levels_visited: Some(SaveLevels {
                visited: self.visited_levels.clone(),
                navigation_dirty: self.navigation_dirty,
            }),
            entities: Some(entities),
            kills: Some(crate::logic::kills::with(|kills| kills.clone())),
            doors: Some(crate::logic::door_memory::with(|memory| memory.clone())),
            camera: Some(SaveCamera {
                pose: saved_camera_pose(self.camera.pose()),
                person_return: self.person_camera_return.map(saved_camera_pose),
            }),
            depot: self.storebox.as_ref().map(|state| SaveDepot {
                name: state.name.clone(),
                items: state.items.clone(),
            }),
            turn_current: Some(self.turn_ring.current()),
            squad: Some(self.squad.saved()),
            rng: Some(SaveRng {
                integer_state,
                real_state,
            }),
            ground: Some(self.world_drops.clone()),
            // W5c ≙ `sub_56D630` (запись): обход списка `HackVehicleMgr` и eid каждого
            // узла (+ терминатор-ноль, который у порта несёт длина вектора). Порядок =
            // порядок взлома — он же порядок панелей и номеров значков.
            hacked_vehicles: Some(self.hack_vehicle_roster.clone()),
            // §A2(в): открытые DynObject-наборы байтом фазы (см. сборку куска выше).
            door_phases: (!door_phases.is_empty()).then_some(door_phases),
        })
    }

    /// Перезаписать живые состояния ЭТОЙ сцены из сейва — шаг 3 тракта
    /// лоада ([`Self::load_saved_debug_with_progress`], ≙ `sub_50FC80`). Сце́нско-независимые
    /// куски (кампания/PoL/убитые/двери) к этому моменту уже в синглтонах
    /// ([`crate::logic::saves::apply`] ДО построения уровня).
    ///
    /// Тела: полная реставрация раскладки 256 слотов — занятый слот получает логику сейва
    /// (рендер и шина свежей записи остаются: их в файле нет по §2.3), пустой в сейве слот
    /// освобождается, живой в сейве, но не знакомый свежей расстановке — засеивается
    /// (скриптовый спавн; без фигуры, `drawn: None`). Оружие у отсутствующих кусков
    /// (`None`) НЕ трогается: файл старой волны обязан грузиться в новую сборку.
    pub fn apply_loaded(&mut self, save: &crate::logic::saves::SaveData) {
        if let Some(purse) = &save.purse {
            self.purse.apply_saved(purse);
        }
        if let Some(handbook) = &save.handbook {
            self.handbook.apply_saved(handbook);
        }
        if let Some(levels) = &save.levels_visited {
            self.visited_levels = levels.visited.clone();
            self.navigation_dirty = levels.navigation_dirty;
        }
        if let Some(rng) = &save.rng {
            self.rng = Lehmer::with_states(rng.integer_state, rng.real_state);
        }
        if let Some(squad) = &save.squad {
            self.squad.apply_saved(squad);
        }
        if let Some(saved) = &save.entities {
            // Сначала дырки: слоты, которых в сейве нет, а свежая расстановка заполнила.
            let saved_slots: BTreeSet<usize> = saved.iter().map(|body| body.number).collect();
            for slot in 0..registry::SLOTS {
                if !saved_slots.contains(&slot) {
                    self.entities.erase_if_occupied(slot);
                }
            }
            // Затем записи — по возрастанию номера, как пишет оригинал.
            for body in saved {
                let word = registry::EntityWord::from_raw(body.word);
                let crew = (body.crew_count > 0)
                    .then(|| crate::logic::carrier::CrewStrategy::restore(body.crew_count));
                if let Some(live) = self.entities.payload_mut(body.number) {
                    // Живая запись: логика — из сейва, рендер/шина — свежие.
                    live.placement = body.placement.clone();
                    live.carrier = body.carrier;
                    live.crew = crew;
                    live.player_aboard = body.player_aboard;
                    live.stock = body.stock.clone();
                    live.death_strategy = body.death_strategy;
                    // Слово вида: его живой писатель один (`set_team`), младший байт — он же
                    // сторона; остальное у живой записи не меняется.
                    self.entities.set_team(body.number, word.team());
                } else {
                    // Свежая расстановка о нём не знает — логика без фигуры.
                    let mut bus = observers::ObserverBus::new();
                    if word.kind() == registry::KIND_PEOPLE {
                        for event in observers::HUMAN_SOUND_STRATEGY_CODES {
                            bus.subscribe(ObserverId::HUMAN_SOUND_STRATEGY, event);
                        }
                    }
                    let restored = Body {
                        placement: body.placement.clone(),
                        drawn: None,
                        drawn_parked: None,
                        stance_pools: None,
                        stock: body.stock.clone(),
                        death_strategy: body.death_strategy,
                        playing: None,
                        bus,
                        carrier: body.carrier,
                        crew,
                        player_aboard: body.player_aboard,
                    };
                    self.entities.restore_slot(body.number, word, restored);
                }
            }
        }
        if let Some(ground) = &save.ground {
            self.world_drops = ground.clone();
        }
        // W5c ≙ `sub_56D630` (чтение): список чистится и восстанавливается поиском
        // сущности по eid (у порта eid = номер слота реестра, уже восстановленный куском
        // `entities` выше) через ту же дверь, что добавляла. Номер без тела пропускается:
        // у оригинала `sub_516550`/`sub_515C40` отвечали бы пустым указателем. `None`
        // (файл ≤ v4) остаётся пустым списком — списковое членство не выдумывается.
        if let Some(hacked) = &save.hacked_vehicles {
            self.hack_vehicle_roster = hacked
                .iter()
                .copied()
                .filter(|number| self.try_body(*number).is_some())
                .collect();
        }
        if let Some(camera) = &save.camera {
            self.camera.place_at(live_camera_pose(camera.pose));
            self.person_camera_return = camera.person_return.map(live_camera_pose);
        }
        // Открытость окна — состояние кадра (§2.4): полка восстанавливается закрытой.
        if let Some(depot) = &save.depot {
            self.storebox = Some(StoreBoxState {
                name: depot.name.clone(),
                items: depot.items.clone(),
            });
        }
        self.storebox_open = false;
        if let Some(turn_current) = save.turn_current {
            self.turn_ring.restore_current(turn_current);
        }
        if let Some(pol) = &save.pol {
            // dword_710F24 ОДИН: `journal_stamp` волны 1 — он же штамп справочника сцены
            // ([`Self::handbook_stamp`]; poll днями позже перечитает его же).
            self.journal_stamp = pol.journal_stamp;
            self.handbook_stamp = pol.journal_stamp;
        }
        // §A2(в) ≙ `sub_57A810`/`sub_524280`: сохранённые фазы дверей ставятся на
        // СВЕЖУЮ сборку — она построила все двери запертыми, лоад открывает записанные.
        // `Doors::set_open` — тот же `SetOpen sub_4367F0`, каким ставит фазу оригинал:
        // флаг + фаза + ПЕРЕЗАПИСЬ РЁБЕР (проём становится проходимым). Часы новой сцены
        // не двигались — окно движения двери после лоада живёт хвостом и тут же гаснет.
        if let Some(phases) = &save.door_phases {
            let Self {
                doors, sealed_grid, ..
            } = self;
            let now = self.clock_seconds;
            if let Some(sealed) = sealed_grid.as_mut() {
                let grid = sealed.door_edges_mut();
                for (name, open) in phases {
                    if *open != 0 {
                        let _ = doors.set_open(name, grid, true, now);
                    }
                }
            }
            // Зона хода заливалась против запертого мира — открытие дверей её ломает.
            self.anchored_overlay = None;
        }
    }
}
