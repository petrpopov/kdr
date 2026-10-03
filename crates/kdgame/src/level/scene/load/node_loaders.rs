//! Загрузка уровня: узловые и отладочные загрузчики, применение сохранённого состояния, снимок сцены.

use crate::level::assets::LevelAssets;
use crate::level::scene::*;

impl GameScene {
    /// Диагностика на Canvas остаётся доступной, даже если GPU-сцена не создавалась. `system_config` едет в [`DiagnosticScene`], чтобы её обработчик «назад в главное меню» передал ТЕ ЖЕ настройки в [`MenuScene::open`], а не потерял их (почему значение нельзя перечитывать с диска посреди сессии — в доке поля [`LevelData::system_config`]).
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

    /// Превращает отказ прямой загрузки в обязательную Canvas-сцену ошибки.
    pub fn load_node(
        assets: Rc<Assets>,
        level_name: &str,
        system_config: &SystemConfig,
    ) -> SceneNode {
        Self::load_node_debug(assets, level_name, &DebugOptions::default(), system_config)
    }

    /// [`Self::load_node`] плюс переопределение командной строки `-pose x,y,z,yawDeg,pitchDeg` ([`crate::core::cli::LaunchOptions::pose`]): живой запуск кадрируется так же, как офскрин-капчура или скриншот оригинала (сравнение «примерно в том же месте» заставило целый раунд анализа яркости окна мерить две разные поверхности).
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

    /// [`Self::load_node_posed`] плюс любое другое переопределение [`DebugOptions`] — тонкая обёртка над [`Self::load_debug`] в `SceneNode`; логика переопределений и способ проверить результат в тестах — у того метода.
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

    /// [`Self::load_node_debug`] с живой загрузочной полосой — точка, через которую экран загрузки подключён к рантайму. Единственный вызывающий — `shell::loading_screen::LoadingScene::tick`, намеренно: экран обязан рисоваться и презентоваться на каждой эмиссии, а поверхность приходит в сцену только внутри `tick`/`on_event` (`skin_ui::scene::Presenter`). Оба пути входа порта — кнопка «Новая» (`shell::scenes`) и флаг `-level` (`shell::app::route_scene`) — переключают на эту сцену, а не зовут загрузчик сами. Отдельная функция, а не параметр [`Self::load_node_debug`], по той же причине, что и [`DebugOptions`]: у четырёх обёрток уже по четыре позиционных аргумента, и пятый `&mut` позволил бы любому вызывающему промахнуться молча. Дефолт — no-op: корпус, оракл и примеры об экране не знают.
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

    /// [`Self::load`] плюс все переопределения [`DebugOptions`] (`-pose`/`-entry`/`-phase`/`-possess-any`); возвращает конкретную сцену, а не непрозрачный `SceneNode`, чтобы вызывающий (на практике тест) мог проверить камеру, [`LevelData::campaign_phase`] и [`DebugFlags::possess_any`] напрямую ([`Self::load_node_debug`] — то же в обёртке для shell).
    /// `options.pose` побеждает `options.entry`: `-pose` гарантирует точный воспроизводимый кадр, `-entry` — лишь приближённый, нацеленный на точку перехода. `options.possess_any` применяется через [`Self::set_possess_any`] сразу после построения (почему post-construction, а не поле конструктора — в доке сеттера).
    /// Один `&DebugOptions` заменил пару-близнецов `load_debug`/`load_debug_with_possession` (и пару `load_node_debug`): у каждой уже шесть позиционных параметров, последний — голый `bool`, который вызывающий мог передать не в той позиции; следующий флаг отладки добавит поле [`DebugOptions`], а не третью функцию-близнеца.
    /// `system_config` — ОТДЕЛЬНЫЙ параметр, а не поле [`DebugOptions`], нарочно: [`DebugOptions::default`] значит «ничего не переопределено», а [`SystemConfig::default`] — настоящее осмысленное значение (каждый ключ по умолчанию реестра), которое вызывающий должен выбрать сознательно; вложенное в `DebugOptions`, оно позволило бы забыть его молча. Это единственный вход настоящей игры, разрешающий поведение за `system.cfg` по настоящему файлу (`shell::app::route_scene`, значение читает один раз `shell::app::run` при старте).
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

    /// [`Self::load_debug`] с приёмником загрузочной полосы — см. [`LoadProgressSink`] и [`Self::load_node_debug_with_progress`].
    pub fn load_debug_with_progress(
        assets: Rc<Assets>,
        level_name: &str,
        options: &DebugOptions,
        system_config: &SystemConfig,
        progress: LoadProgressSink<'_>,
    ) -> Result<Self, GameLoadError> {
        // Не `Self::load_with_phase` (через неё идут все остальные публичные загрузчики): `-give` должен дойти до самой [`load_population`] (почему его нельзя применить post-construction, как `pose`/`entry`/`possess_any` ниже, — в доке [`DebugOptions::give`]), а публичная сигнатура [`load_with_phase`] растить под этот флаг не должна (ловушка функции-близнеца, ради избегания которой существует `DebugOptions`).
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

    /// Загрузка уровня ИЗ СЕЙВА — аналог тракта `LoadingMenu (47A1F0)`: экран-менеджер сносит уровень целиком и строит ОБЫЧНЫМ входом, затем куски перезаписывают состояние. Три шага, порядок несущий:
    /// 1. [`crate::logic::saves::apply`] — независимые от сцены синглтоны (кампания, живое PoL, убитые, память дверей) ДО построения: свежая расстановка обязана пройти вето от восстановленных списков убитых и получить восстановленную память дверей (§2.3);
    /// 2. обычная постройка уровня с [`Incoming`] из сейва (кошелёк/справочник/реестр карт/генератор/камера/отряд) — тот же struct, что везёт их между картами (§5);
    /// 3. [`Self::apply_loaded`] — перезапись живых состояний поверх свежей сборки (≙ `sub_50FC80`: «прогрузка тел с полосой» идёт за сборкой уровня).
    /// Уровень — [`SaveData::header`]`::level` (у оригинала лоад продолжается на карте, где сохранялись). Отладочные переопределения те же, что у [`Self::load_debug_with_progress`].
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
        // Обиды фракций: построение уровня выше — событие 4 спавнера (`[ДИЗ 0x54E25B]`) стёрло рантайм-контейнеры (`sub_575CD0`). Хвост лоада оригинала (`sub_5744A0`) перезаписывает кусок `logic_enemy_detector` ПОВЕРХ этого, и обиды из файла переживают загрузку. Порт применяет куски ДО построения (§2.3 — вето убитых), поэтому на место возвращает только эту половину сразу за построением; кампанию целиком не трогаем, она уже пересчитала эпизод/фазу/выходы из `levels.txt`.
        if let Some(saved) = &save.campaign {
            crate::logic::campaign::with(|live| {
                live.apply_saved_enemy_detector(&saved.enemy_detector);
            });
        }
        scene.apply_loaded(save);
        scene.apply_debug_options(&level_name, options);
        Ok(scene)
    }

    /// [`Self::load_saved_debug_with_progress`] в обёртке [`SceneNode`] — точка, через которую лоад из сейва подключён к экрану загрузки (⟙ [`Self::load_node_debug_with_progress`] для обычного входа). Отказ — диагностический Canvas-экран, не паника: класс «Wrong save version» обязан оставлять процесс живым.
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

    /// Хвост [`Self::load_debug_with_progress`] и [`Self::load_saved_debug_with_progress`]: пост-строительные оверрайды `-possess-any`/`-sandbox`/`-seedanger`/`-autoturn`/`-freelook`/`-path-preview` и выбор между `-pose` и `-entry`. Вынесен, чтобы у загрузки из сейва это был ТОТ ЖЕ код, а не копия.
    pub(in crate::level::scene) fn apply_debug_options(
        &mut self,
        level_name: &str,
        options: &DebugOptions,
    ) {
        self.set_possess_any(options.possess_any);
        // `-freelook`: единственное место, где свободный взгляд включается; без него сцена остаётся на тактическом курсоре всю сессию, и мышь не захватывает камеру.
        self.rig.free_look_enabled = options.free_look;
        if options.free_look {
            self.rig.tactical_cursor = false;
            eprintln!(
                "kdr level {level_name}: -freelook: mouse grabs the camera, `T` switches back to \
                 the tactical cursor"
            );
        }
        // `-path-preview`: единственное место, где включается собственный предпросмотр маршрута под курсором; без него слой 0 отвечает ровно то, что `PathShowDrv` — маршрут идущего тела и ничего, пока никто не идёт ([`GridOverlay::path_preview`]).
        if options.path_preview {
            self.set_path_preview(true);
            eprintln!(
                "kdr level {level_name}: -path-preview: the route to the hex under the cursor is \
                 drawn in path_grid -- a DEBUG option of the port, the original draws no such thing"
            );
        }
        if options.sandbox {
            // Закрепить, а не просто выставить: `refresh_combat_mode` перепрашивает видимость в начале каждого хода и в конце каждой ходьбы, и всё, что слабее закрепления, перевернулось бы при первом появлении врага в поле зрения.
            self.debug_pin_combat_mode(Some(false));
            eprintln!(
                "kdr level {level_name}: -sandbox: combat mode PINNED off -- move points are not \
                 spent and the turn stays with the player"
            );
        }
        if let Some(danger) = options.seen_danger {
            // Вход опасности плеера музыки, закреплённый на сессию (≙ `-sandbox` для боевого флага).
            self.pin_seen_danger(Some(danger));
        }
        if options.autoturn {
            self.turn.autoturn = true;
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

    /// Снять ПОЛНЫЙ сейв ([`crate::logic::saves::SaveData`] со всеми кусками — тела, кошелёк, справочник, реестр карт, убитые, двери, фазы дверей, камера, прилавок, кольцо, отряд, генератор, пол). Гейт «мир осел» (шесть условий покоя) был ПРИДУМКОЙ ПОРТА и СНЯТ: у оригинала тракт квиксейва [ПСК `sub_465200`] не содержит ни одной проверки; запись (`sub_50EC10`) идёт из модального состояния экрана, где мир не тикает (`FormMgr::pump` не зовёт кадровую `GameForm`). Эффективная модальность порта — заморозка в [`Self::tick`] при открытом внутриигровом меню (`self.shell.options.is_some()`): сохранение из меню всегда снимает СТОЯЩИЙ мир. Отказ один: кампании в этом потоке нет.
    /// # Errors
    /// [`crate::logic::saves::CaptureError::NoCampaign`] — в этом потоке кампания не поднята.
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

        // ≙ секция `logic_objects_mgr` (`sub_57A810` пишет, `sub_524280` ставит): открытые DynObject-наборы — байтом фазы. Байт = «открыто»: флаг состояния (`Door::open`) ИЛИ фаза за половиной (у `sub_522C10` оригинала читается фаза; флаг добавлен, потому что форс-открытие взрывом у порта фазу не анимирует — иначе снесённую взрывом дверь лоад запер бы обратно). Закрытые не пишутся: свежая сборка строит все двери запертыми.
        let clock = self.world.clock_seconds;
        let door_phases: Vec<(String, u8)> = self
            .objects
            .doors
            .cells()
            .names()
            .filter(|name| {
                self.objects.doors.get(name).is_some_and(|door| door.open)
                    || self
                        .objects
                        .doors
                        .phase(name, clock)
                        .is_some_and(|phase| phase > 0.5)
            })
            .map(|name| (name.to_owned(), 1))
            .collect();

        // Кусок `logic_entities`: все живые записи реестра, номер слота — адрес.
        let entities: Vec<SaveBody> = self
            .world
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
        let (integer_state, real_state) = self.world.rng.states();
        Ok(SaveData {
            header: SaveHeader {
                magic: SAVE_MAGIC,
                format_version: SAVE_FORMAT_VERSION,
                // Уровень — СО СЦЕНЫ: ключ секций дверей/убитых, где сохранялись.
                level: self.level.name.clone(),
                episode: campaign.episode,
                phase: campaign.phase,
                unix_time: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|elapsed| elapsed.as_secs())
                    .unwrap_or_default(),
            },
            campaign: Some(campaign),
            pol: Some(pol),
            purse: Some(self.trade.purse.saved()),
            handbook: Some(self.database.handbook.saved()),
            levels_visited: Some(SaveLevels {
                visited: self.navigation.visited_levels.clone(),
                navigation_dirty: self.navigation.dirty,
            }),
            entities: Some(entities),
            kills: Some(crate::logic::kills::with(|kills| kills.clone())),
            doors: Some(crate::logic::door_memory::with(|memory| memory.clone())),
            camera: Some(SaveCamera {
                pose: saved_camera_pose(self.rig.camera.pose()),
                person_return: self.rig.person_return.map(saved_camera_pose),
            }),
            depot: self.inventory.storebox.as_ref().map(|state| SaveDepot {
                name: state.name.clone(),
                items: state.items.clone(),
            }),
            turn_current: Some(self.turn.ring.current()),
            squad: Some(self.world.squad.saved()),
            rng: Some(SaveRng {
                integer_state,
                real_state,
            }),
            ground: Some(self.objects.drops.clone()),
            // ≙ `sub_56D630` (запись): обход списка `HackVehicleMgr` и eid каждого узла (+ терминатор-ноль, который у порта несёт длина вектора). Порядок = порядок взлома — он же порядок панелей и номеров значков.
            hacked_vehicles: Some(self.sighting.hack_vehicle_roster.clone()),
            // Открытые DynObject-наборы байтом фазы (см. сборку куска выше).
            door_phases: (!door_phases.is_empty()).then_some(door_phases),
        })
    }

    /// Перезаписать живые состояния ЭТОЙ сцены из сейва — шаг 3 тракта лоада ([`Self::load_saved_debug_with_progress`], ≙ `sub_50FC80`). Независимые от сцены куски (кампания/PoL/убитые/двери) к этому моменту уже в синглтонах ([`crate::logic::saves::apply`] ДО построения). Тела: полная реставрация раскладки 256 слотов — занятый слот получает логику сейва (рендер и шина свежей записи остаются: их в файле нет), пустой в сейве слот освобождается, живой в сейве, но не знакомый свежей расстановке — засеивается (скриптовый спавн, без фигуры, `drawn: None`). Оружие у отсутствующих кусков (`None`) НЕ трогается: файл старой волны обязан грузиться в новую сборку.
    pub fn apply_loaded(&mut self, save: &crate::logic::saves::SaveData) {
        if let Some(purse) = &save.purse {
            self.trade.purse.apply_saved(purse);
        }
        if let Some(handbook) = &save.handbook {
            self.database.handbook.apply_saved(handbook);
        }
        if let Some(levels) = &save.levels_visited {
            self.navigation.visited_levels = levels.visited.clone();
            self.navigation.dirty = levels.navigation_dirty;
        }
        if let Some(rng) = &save.rng {
            self.world.rng = Lehmer::with_states(rng.integer_state, rng.real_state);
        }
        if let Some(squad) = &save.squad {
            self.world.squad.apply_saved(squad);
        }
        if let Some(saved) = &save.entities {
            // Сначала дырки: слоты, которых в сейве нет, а свежая расстановка заполнила.
            let saved_slots: BTreeSet<usize> = saved.iter().map(|body| body.number).collect();
            for slot in 0..registry::SLOTS {
                if !saved_slots.contains(&slot) {
                    self.world.entities.erase_if_occupied(slot);
                }
            }
            // Затем записи — по возрастанию номера, как пишет оригинал.
            for body in saved {
                let word = registry::EntityWord::from_raw(body.word);
                let crew = (body.crew_count > 0)
                    .then(|| crate::logic::carrier::CrewStrategy::restore(body.crew_count));
                if let Some(live) = self.world.entities.payload_mut(body.number) {
                    // Живая запись: логика — из сейва, рендер/шина — свежие.
                    live.placement = body.placement.clone();
                    live.carrier = body.carrier;
                    live.crew = crew;
                    live.player_aboard = body.player_aboard;
                    live.stock = body.stock.clone();
                    live.death_strategy = body.death_strategy;
                    // Слово вида: его живой писатель один (`set_team`), младший байт — он же
                    // сторона; остальное у живой записи не меняется.
                    self.world.entities.set_team(body.number, word.team());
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
                    self.world
                        .entities
                        .restore_slot(body.number, word, restored);
                }
            }
        }
        if let Some(ground) = &save.ground {
            self.objects.drops = ground.clone();
        }
        // ≙ `sub_56D630` (чтение): список чистится и восстанавливается поиском сущности по eid (у порта eid = номер слота реестра, уже восстановленный куском `entities`) через ту же дверь, что добавляла. Номер без тела пропускается: у оригинала `sub_516550`/`sub_515C40` ответили бы пустым указателем. `None` (файл ≤ v4) остаётся пустым списком — списковое членство не выдумывается.
        if let Some(hacked) = &save.hacked_vehicles {
            self.sighting.hack_vehicle_roster = hacked
                .iter()
                .copied()
                .filter(|number| self.try_body(*number).is_some())
                .collect();
        }
        if let Some(camera) = &save.camera {
            self.rig.camera.place_at(live_camera_pose(camera.pose));
            self.rig.person_return = camera.person_return.map(live_camera_pose);
        }
        // Открытость окна — состояние кадра: полка восстанавливается закрытой.
        if let Some(depot) = &save.depot {
            self.inventory.storebox = Some(StoreBoxState {
                name: depot.name.clone(),
                items: depot.items.clone(),
            });
        }
        self.inventory.storebox_open = false;
        if let Some(turn_current) = save.turn_current {
            self.turn.ring.restore_current(turn_current);
        }
        if let Some(pol) = &save.pol {
            // `dword_710F24` ОДИН: `journal_stamp` — он же штамп справочника сцены ([`Database::stamp`]; опрос позже перечитает его же).
            self.journal.stamp = pol.journal_stamp;
            self.database.stamp = pol.journal_stamp;
        }
        // ≙ `sub_57A810`/`sub_524280`: сохранённые фазы дверей ставятся на СВЕЖУЮ сборку — она построила все двери запертыми, лоад открывает записанные. `Doors::set_open` — тот же `SetOpen sub_4367F0`, каким ставит фазу оригинал: флаг + фаза + ПЕРЕЗАПИСЬ РЁБЕР (проём становится проходимым). Часы новой сцены не двигались: окно движения двери после лоада живёт хвостом и тут же гаснет.
        if let Some(phases) = &save.door_phases {
            let Self {
                objects: WorldObjects { doors, .. },
                world: World { sealed_grid, .. },
                ..
            } = self;
            let now = self.world.clock_seconds;
            if let Some(sealed) = sealed_grid.as_mut() {
                let grid = sealed.door_edges_mut();
                for (name, open) in phases {
                    if *open != 0 {
                        let _ = doors.set_open(name, grid, true, now);
                    }
                }
            }
            // Зона хода заливалась против запертого мира — открытие дверей её ломает.
            self.overlay.anchored = None;
        }
    }
}
