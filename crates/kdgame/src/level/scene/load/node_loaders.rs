//! Загрузка уровня: узловые и отладочные загрузчики, применение сохранённого состояния, снимок сцены.

use crate::level::scene::*;

impl GameScene {
    /// Диагностика на Canvas остаётся доступной, даже если GPU-сцена не создавалась. `system_config` едет в `DiagnosticScene`, чтобы её обработчик «назад в главное меню» передал ТЕ ЖЕ настройки в [`MenuScene::open`], а не потерял их (почему значение нельзя перечитывать с диска посреди сессии — в доке поля `LevelData::system_config`).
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

    /// [`Self::load`] плюс все переопределения [`DebugOptions`] (`-pose`/`-entry`/`-phase`/`-possess-any`); возвращает конкретную сцену, а не непрозрачный `SceneNode`, чтобы вызывающий (на практике тест) мог проверить камеру, `LevelData::campaign_phase` и `DebugFlags::possess_any` напрямую.
    /// `options.pose` побеждает `options.entry`: `-pose` гарантирует точный воспроизводимый кадр, `-entry` — лишь приближённый, нацеленный на точку перехода. `options.possess_any` применяется через [`Self::set_possess_any`] сразу после построения (почему post-construction, а не поле конструктора — в доке сеттера).
    /// `system_config` — ОТДЕЛЬНЫЙ параметр, а не поле [`DebugOptions`], нарочно: [`DebugOptions::default`] значит «ничего не переопределено», а [`SystemConfig::default`] — настоящее осмысленное значение (каждый ключ по умолчанию реестра), которое вызывающий должен выбрать сознательно; вложенное в `DebugOptions`, оно позволило бы забыть его молча. Это единственный вход настоящей игры, разрешающий поведение за `system.cfg` по настоящему файлу (`shell::app::route_scene`, значение читает один раз `shell::app::run` при старте).
    /// Загрузочная полоса, лоад из сейва и узел сцены — через [`Self::open`] и [`Self::node_of`] ([`Self::open_node`] — то же без экрана загрузки).
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn load_debug(
        assets: Rc<Assets>,
        level_name: &str,
        options: &DebugOptions,
        system_config: &SystemConfig,
    ) -> Result<Self, GameLoadError> {
        Self::open(
            assets,
            LoadRequest::new(LevelSource::Name(level_name))
                .debug(options)
                .config(system_config),
        )
    }

    /// Хвост [`Self::open`] с отладочными опциями: пост-строительные оверрайды `-possess-any`/`-sandbox`/`-seedanger`/`-autoturn`/`-freelook`/`-path-preview` и выбор между `-pose` и `-entry`. Вынесен, чтобы у загрузки из сейва это был ТОТ ЖЕ код, а не копия.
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
                "kdrport level {level_name}: -freelook: mouse grabs the camera, `T` switches back to \
                 the tactical cursor"
            );
        }
        // `-path-preview`: единственное место, где включается собственный предпросмотр маршрута под курсором; без него слой 0 отвечает ровно то, что `PathShowDrv` — маршрут идущего тела и ничего, пока никто не идёт ([`GridOverlay::path_preview`]).
        if options.path_preview {
            self.set_path_preview(true);
            eprintln!(
                "kdrport level {level_name}: -path-preview: the route to the hex under the cursor is \
                 drawn in path_grid -- a DEBUG option of the port, the original draws no such thing"
            );
        }
        if options.sandbox {
            // Закрепить, а не просто выставить: `refresh_combat_mode` перепрашивает видимость в начале каждого хода и в конце каждой ходьбы, и всё, что слабее закрепления, перевернулось бы при первом появлении врага в поле зрения.
            self.debug_pin_combat_mode(Some(false));
            eprintln!(
                "kdrport level {level_name}: -sandbox: combat mode PINNED off -- move points are not \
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
                "kdrport level {level_name}: -autoturn: the player's turn is handed straight back to \
                 the ring, so the AI sides play on their own"
            );
        }
        if let Some(phase) = options.phase {
            eprintln!(
                "kdrport level {level_name}: -phase {phase}: population resolved against this \
                 phase, plus the level-load defaults"
            );
        }
        if let Some(pose) = options.pose {
            self.set_camera_pose(pose);
        } else if let Some(entry) = options.entry {
            if let Err(message) = self.aim_camera_at_entry(entry) {
                eprintln!("kdrport level {level_name}: {message}");
            }
        }
    }

    /// Снять ПОЛНЫЙ сейв ([`crate::logic::saves::SaveData`] со всеми кусками — тела, кошелёк, справочник, реестр карт, убитые, двери, фазы дверей, камера, прилавок, кольцо, отряд, генератор, пол). Гейт «мир осел» (шесть условий покоя) был ПРИДУМКОЙ ПОРТА и СНЯТ: у оригинала тракт квиксейва {ПСК `sub_465200`} не содержит ни одной проверки; запись (`sub_50EC10`) идёт из модального состояния экрана, где мир не тикает (`FormMgr::pump` не зовёт кадровую `GameForm`). Эффективная модальность порта — заморозка в [`Self::tick`] при открытом внутриигровом меню (`self.shell.options.is_some()`): сохранение из меню всегда снимает СТОЯЩИЙ мир. Отказ один: кампании в этом потоке нет.
    /// # Errors
    /// [`crate::logic::saves::CaptureError::NoCampaign`] — в этом потоке кампания не поднята.
    pub fn snapshot(
        &self,
    ) -> Result<crate::logic::saves::SaveData, crate::logic::saves::CaptureError> {
        use crate::logic::saves::{
            SaveBody, SaveCamera, SaveData, SaveHeader, SaveLevels, SaveOrigin, SaveRng,
            SAVE_FORMAT, SAVE_FORMAT_VERSION,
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
                    // Слот 2 стратегии `sub_582AF0`: номер водителя или `0` (`{ДИЗ 0x582B1A..0x582B4D}`).
                    crew_driver: Some(body.driver().unwrap_or(0)),
                    stock: body.stock.clone(),
                    death_strategy: body.death_strategy,
                }
            })
            .collect();
        let (integer_state, real_state) = self.world.rng.states();
        let (shields, thrown_cameras) = self.saved_shield_pools();
        Ok(SaveData {
            header: SaveHeader {
                format: SAVE_FORMAT.to_owned(),
                format_version: SAVE_FORMAT_VERSION,
                // Уровень — СО СЦЕНЫ: ключ секций дверей/убитых, где сохранялись.
                level: self.level.name.clone(),
                episode: campaign.episode,
                phase: campaign.phase,
                unix_time: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|elapsed| elapsed.as_secs())
                    .unwrap_or_default(),
                // Имя слота ставит записывающий (панель сохранения, F5): снимок мира его не знает.
                description: String::new(),
                origin: Some(SaveOrigin::Port),
                converter: self
                    .level
                    .assets
                    .converted()
                    .map(|converted| converted.stamp.clone()),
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
            depot: Some(self.saved_depot()),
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
            // `VehicleContext+0x44` (`sub_518A20` пишет в кусок сущности): остаток патронов машин, что уже стреляли.
            machine_ammo: (!self.inflight.machine_ammo.is_empty()).then(|| {
                self.inflight
                    .machine_ammo
                    .iter()
                    .map(|(&number, &ammo)| (number, ammo))
                    .collect()
            }),
            dismounted_machines: (!self.inflight.dismounted.is_empty())
                .then(|| self.inflight.dismounted.iter().copied().collect()),
            shields: Some(shields),
            thrown_cameras: Some(thrown_cameras),
            ground_fires: Some(self.audio.effects.saved_ground_fires()),
            destroyed: Some(crate::logic::destroyed_memory::with(|memory| {
                memory.clone()
            })),
            hero_records: Some(crate::logic::hero_records::all()),
            spectator: Some(self.saved_spectator()),
            corpses: Some(self.saved_corpses()),
            helper: crate::logic::helper::saved(),
            hero_roster: Some(crate::logic::squad::roster::peek(|roster| roster.saved())),
            hero_roster_rev: Some(crate::logic::saves::HERO_ROSTER_REV),
            game_stats: Some(crate::logic::game_stats::snapshot()),
            vehicles: Some(crate::logic::vehicle_memory::snapshot()),
            // YOLO: незавершённые штрафы вынутых имплантов (в `SaveBody` их нет).
            implant_penalties: {
                let penalties: Vec<_> = self
                    .bodies()
                    .filter(|(_, body)| body.implant_shock || !body.implant_fades.is_empty())
                    .map(|(number, body)| crate::logic::saves::SaveImplantPenalty {
                        number,
                        shock: body.implant_shock,
                        fades: body.implant_fades.clone(),
                    })
                    .collect();
                (!penalties.is_empty()).then_some(penalties)
            },
        })
    }

    /// Кусок `logic_player_spectator`: «видели», «нарисованы» и значки, номерами тел.
    fn saved_spectator(&self) -> crate::logic::saves::SaveSpectator {
        let sorted = |set: &std::collections::HashSet<usize>| {
            let mut numbers: Vec<usize> = set.iter().copied().collect();
            numbers.sort_unstable();
            numbers
        };
        crate::logic::saves::SaveSpectator {
            ever_seen: sorted(&self.sighting.ever_seen),
            drawn: sorted(&self.sighting.drawn_marks),
            enemy_icons: self.sighting.enemy_icon_roster.clone(),
        }
    }

    /// Кусок `CPOOL`: трупы людей карты в порядке склада ([`CorpseDisplay::remains`]).
    fn saved_corpses(&self) -> Vec<crate::logic::saves::SaveCorpse> {
        self.objects
            .corpses
            .iter()
            .filter_map(|corpse| {
                let display = corpse.display();
                let remains = display.remains.as_ref()?;
                Some(crate::logic::saves::SaveCorpse {
                    was_number: corpse.was_number(),
                    person: remains.person.clone(),
                    section: remains.section,
                    team: remains.team.clone(),
                    label: remains.label.clone(),
                    zone: remains.zone.clone(),
                    record: remains.record,
                    position: display.position,
                    facing_degrees: display.facing_degrees,
                    crouching: remains.crouching,
                    held: remains.held.clone(),
                    armor: remains.armor.clone(),
                    death_clip: display.death_clip,
                    orphaned: display.orphaned,
                })
            })
            .collect()
    }

    /// Перезаписать живые состояния ЭТОЙ сцены из сейва — шаг 3 тракта лоада ([`Self::open`], ≙ `sub_50FC80`). Независимые от сцены куски (кампания/PoL/убитые/двери/разрушенное/записи героев) к этому моменту уже в синглтонах ([`crate::logic::saves::apply`] ДО построения). Тела и трупы без записи построены из этого же сейва при сборке (`restore_population`, как `sub_50EC10`: реестр сносится и строится из файла, расстановки нет) — им возвращается логика файла поверх того, что раздал вход на карту. Отсутствующие куски (`None`) не трогают сцену: файл старой волны обязан грузиться в новую сборку.
    /// Тела к этому моменту уже построены из этого же сейва при сборке (`restore_population`): им
    /// возвращается только логика файла (вход на карту успел выдать очки хода и стойки), фигуры не
    /// трогаются.
    pub fn apply_loaded(&mut self, save: &crate::logic::saves::SaveData) {
        // «Помощник»: куска нет (старый сейв) — подсказки строятся заново.
        crate::logic::helper::apply_saved(save.helper.as_ref());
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
            self.reapply_saved_placements(saved);
            if let Some(corpses) = &save.corpses {
                self.lay_registered_corpses(corpses);
            }
            // Отряд оригинала — все люди стороны 4 (`sub_5C64B0`, обход `0x100`/`4`); сейв, снятый сборкой, где герой из `spawnz` в список не попадал, приносит его вне списка — вносим.
            self.enlist_spawned_squad_bodies();
            if save.vehicles.is_none() {
                self.repair_squad_cars_of_old_saves();
            }
        }
        if let Some(ground) = &save.ground {
            self.objects.drops = ground.clone();
        }
        // ≙ `logic_player_spectator` (чтение): память «видели», нарисованность и значки — номерами тел,
        // уже восстановленных куском `entities`; номер без тела пропускается.
        if let Some(spectator) = &save.spectator {
            let living: Vec<usize> = self.body_numbers().collect();
            let alive = |number: &usize| living.contains(number);
            self.sighting.ever_seen = spectator.ever_seen.iter().copied().filter(alive).collect();
            self.sighting.drawn_marks = spectator.drawn.iter().copied().filter(alive).collect();
            self.sighting.enemy_icon_roster = spectator
                .enemy_icons
                .iter()
                .copied()
                .filter(alive)
                .collect();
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
        // ≙ `logic_shield_pool`/`logic_camera_pool` (чтение `sub_52E0C0`/`sub_52D280`): записи пулов ставятся заново вместе с эффектами.
        self.restore_shield_pools(save.shields.as_deref(), save.thrown_cameras.as_deref());
        // ≙ `logic_risk_area` (`sub_52DDE0`, чтение): горящая земля зажигается заново, счётчики ходов — как были.
        if let Some(fires) = &save.ground_fires {
            let now = self.world.clock_seconds;
            self.audio
                .effects
                .restore_ground_fires(&self.audio.effect_table, fires, now);
        }
        // Открытость окна — состояние кадра: полка восстанавливается закрытой.
        if let Some(depot) = &save.depot {
            crate::logic::container_shelves::replace_all(depot.shelves.clone());
            if !depot.name.is_empty() {
                let key = if depot.key.is_empty() {
                    crate::logic::container_shelves::key(&self.level.name, &depot.name)
                } else {
                    depot.key.clone()
                };
                self.inventory.storebox = Some(StoreBoxState {
                    key,
                    name: depot.name.clone(),
                    items: depot.items.clone(),
                });
            }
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
        // ≙ `sub_518A20` (чтение): остаток патронов машины встаёт на тело по номеру. Записи без машины с оружием (тело другой карты, ушло) отбрасываются: у такого тела счёта нет ([`GameScene::machine_ammo_of`]). Нет куска — остаётся начальный остаток, колонка `shots`.
        if let Some(saved) = &save.machine_ammo {
            for &(number, ammo) in saved {
                if self.machine_ammo_of(number).is_some() {
                    self.inflight.machine_ammo.insert(number, ammo.max(0));
                }
            }
        }
        // YOLO: машины, из которых водитель уже вышел, встают по номеру; номер без машины с оружием отбрасывается.
        if let Some(saved) = &save.dismounted_machines {
            for &number in saved {
                if self.machine_ammo_of(number).is_some() {
                    self.inflight.dismounted.insert(number);
                }
            }
        }
        // YOLO: штрафы вынутых имплантов встают на тела по номеру (прибавки каналов уже в записи тела — `entities`; здесь только обездвиживание и расписание восстановления). Номер без тела отбрасывается.
        if let Some(saved) = &save.implant_penalties {
            for penalty in saved {
                if let Some(body) = self.try_body_mut(penalty.number) {
                    body.implant_shock = penalty.shock;
                    body.implant_fades.clone_from(&penalty.fades);
                }
            }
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
