//! Скриптовый спавн и исчезновение тел, вступление заспавненных, экипаж, перенос фракционных правок.

use super::*;

impl GameScene {
    /// Тело `disappear` по номерам: всё, что глагол делает после выбора тел по имени.
    pub(in crate::level::scene) fn disappear_numbers(&mut self, bodies: &[usize]) {
        let bodies = bodies.to_vec();
        // Удаление — деструкция сущности, сигнал 14 словаря задач: `eliminate` снимает наблюдаемого, как при смерти (иначе ушедший Сильвио навсегда держал бы `eliminate(syndicate,plaza)` открытой).
        for &number in &bodies {
            if let Some(placement) = self.try_body(number) {
                self.world
                    .script_eliminate_queue
                    .push(EliminateEvent::Destroy {
                        entity: number,
                        name: placement.sys_name.clone(),
                    });
            }
        }
        // Наглядная часть снимается ПЕРВОЙ, как у оригинала: `{ДИЗ 0x5C69DF..0x5C69F3}` `sub_5C6960` зовёт `sub_5164E0` (→ `sub_546430`, снять узел со сцены) вплотную перед `sub_51F590`.
        // ⚠️ У СМЕРТИ этой пары нет — узел остаётся и становится трупом (`undraw_bodies`). У порта порядок ещё и обязателен: рисуемый индекс лежит в записи, после `erase` спрашивать было бы не у кого.
        self.undraw_bodies(&bodies);
        // Из ОБЩЕГО СПИСКА тело уходит по-настоящему: `PoL::DisappearAct` (`0x633460`) →
        // `sub_5C6960` → `sub_51F590`: слот обнуляется, номера других не меняются. Обход и удаление
        // — одним проходом, как групповой снос `sub_50B960`: шаг ПОСЛЕ обнуления слота (поэтому
        // курсор — значение). Экипаж исчезающего носителя не выбрасывается сразу: трамвай
        // `china_town` «ездит» телепортом `_bus_turn.act` (`disappear`+`spawnz` одним триггером).
        // ОТСТУПЛЕНИЕ: оригинал бросает экипаж «в никуда»; порт держит пассажиров «в пути»
        // ([`RespawnCrew`]): первый `spawnz` техники в прогоне забирает их в новый корпус, иначе
        // [`GameScene::pump_campaign`] выбросит остаток вокруг СТАРОГО места (путь гибели носителя:
        // `sub_5824F0` → `{ДИЗ 0x582666}`).
        for &number in &bodies {
            if self.crew_count_of(number) == 0 {
                continue;
            }
            let (hex, rings) = {
                let placement = self.body(number);
                (placement.hex, placement.footprint_rings)
            };
            let passengers: Vec<usize> = self
                .world
                .entities
                .walk(
                    registry::KIND_PEOPLE,
                    registry::ANY_TEAM,
                    registry::PLACE_IN_CARRIER,
                )
                .filter(|(_, entry)| entry.payload().carrier() == Some(number))
                .map(|(passenger, _)| passenger)
                .collect();
            for &passenger in &passengers {
                // Только поле+бит места: фигуры запаркованы посадкой, клетку никто не занимает, стратегия экипажа уходит вместе с записью носителя.
                self.seat_passenger(passenger, None);
            }
            eprintln!(
                "kdrport level {}: disappear #{number} carries {} passenger(s) -- waiting for the \
                 respawned hull (sub_5824F0's drop is the fallback, not the first move)",
                self.level.name,
                passengers.len()
            );
            // Дедлайн фолбэка: 2 с игрового времени — запас поверх межкадровых разрывов листьев одного акта (обычно 1–2 кадра по 16–50 мс).
            self.world.respawn_crew.push(RespawnCrew {
                hex,
                rings,
                passengers,
                due_tick: self.bus.trace_tick.saturating_add(120),
            });
        }
        // Уходящие пассажиры слезают с носителей ДО удаления ([`Self::leave_any_carrier`]).
        for &number in &bodies {
            self.leave_any_carrier(number);
        }
        // Удаляющий деструктор `HumanEntity` (`sub_512CB0` → `sub_57C640`) пишет запись героя: следующий `spawnz` того же имени вернёт снаряжение и опыт ([`crate::logic::hero_records`]).
        for &number in &bodies {
            if let Some(placement) = self.try_body(number) {
                crate::logic::hero_records::remember(placement);
            }
        }
        let mut cursor =
            self.world
                .entities
                .begin(registry::ANY_KIND, registry::ANY_TEAM, registry::ANY_PLACE);
        while let Some(slot) = cursor.slot() {
            if bodies.contains(&slot) {
                self.world.entities.erase(slot);
            }
            cursor.step(&self.world.entities);
        }
        if self
            .world
            .selected
            .is_some_and(|index| bodies.contains(&index))
        {
            self.world.selected = None;
        }
        for &number in &bodies {
            self.forget_body_number(number);
        }
    }

    /// Порт-онли швы и хелперы bring-тракта: методы [`GameScene`] (не [`ScriptWorld`](crate::logic::pol::world::ScriptWorld)), их зовут только сцена и приёмка.
    ///
    /// `spawnz(X)` ≙ слот 12 спавнера `sub_54B490`, вход `PoL::SpawnAct::execute` (`sub_630730`,
    /// единственный вызывающий). Возвращает число поставленных тел: садятся все строки трёх секций
    /// с ПУСТОЙ `phase` и `sys_id` = `sys_id`, с `quantity` таблицы
    /// ([`crate::logic::spawn_runtime::spawn_by_sys_id`]: без масштаба сложности и вето «убит
    /// раньше»); `{ДАН}` `h_house` несёт `specops` ДВАЖДЫ — `spawnz(specops)` ставит СЕМЬ тел.
    /// `PlacedCharacter` — ещё не тело порта: нужны [`PopulationPlacement`],
    /// [`PlacedCharacterInstance`], пулы клипов стоек, портрет — это [`load_population`] по
    /// таблицам, которые её не переживают, поэтому для прохода она запускается заново
    /// ([`ScriptedSpawn`]), а результат ДОПИСЫВАЕТСЯ. Номера — первые свободные от единицы (`[ДИЗ
    /// 0x516EB7..0x516ECC]`), освобождённый `disappear` номер выдаётся заново. Рисуемые фигуры
    /// смещаются на длину списка (`PreparedLevel::characters` — своя нумерация,
    /// [`Self::drawn_body`]); сброс [`World::gpu`] выводит их на экран: [`GpuScene::render`]
    /// пересобирает уровень из [`World::prepared`], не чаще раза за кадр.
    pub(in crate::level::scene) fn script_spawn(&mut self, sys_id: &str) -> usize {
        let rows = self.scripted_spawn_rows();
        let before: std::collections::BTreeSet<usize> = self.body_numbers().collect();
        let placed = self.script_spawn_with_rows(sys_id, &rows);
        let fresh: Vec<usize> = self
            .body_numbers()
            .filter(|number| !before.contains(number))
            .collect();
        // Спавн-событие для `eliminate` (`62CEA0`) — как у расстановки входа, только позже: кампания сейчас занята актом.
        for &number in &fresh {
            if let Some(placement) = self.try_body(number) {
                if watched_by_eliminate(placement) {
                    self.world
                        .script_eliminate_queue
                        .push(EliminateEvent::Spawn {
                            entity: number,
                            name: placement.sys_name.clone(),
                            group: placement.subteam.clone(),
                        });
                }
            }
        }
        self.world.last_spawnz = (sys_id.to_owned(), fresh);
        placed
    }

    /// Тела глагола сцены 1.8 `who` ([`crate::logic::pol::act_port`]): поставленные последним
    /// `spawnz(who)`, если он был, иначе все живые тела с этим `sys_id`.
    pub(in crate::level::scene) fn script_group(&self, who: &str) -> Vec<usize> {
        let (name, fresh) = &self.world.last_spawnz;
        let alive: Vec<usize> = if name == who {
            fresh
                .iter()
                .copied()
                .filter(|&number| {
                    self.try_body(number)
                        .is_some_and(|placement| placement.sys_name == who)
                })
                .collect()
        } else {
            Vec::new()
        };
        let group = if alive.is_empty() {
            self.bodies()
                .filter(|(_, placement)| placement.sys_name == who)
                .map(|(number, _)| number)
                .collect()
        } else {
            alive
        };
        group
            .into_iter()
            .filter(|&number| !self.is_gone(number))
            .collect()
    }

    /// Добавочные строки спавна ТОЛЬКО для `spawnz`: `Scripts/Spawn/scripted/<уровень>.txt`, формат
    /// таблицы спавна. `{ВЫВ ПОРТА}` Нужны сценам доремастера 1.8 (`kdrport_update/pc18/`): у
    /// `game.exe` тела сцен создаются в коде (`sub_5AE1C0(name, 1)` → `sub_53FAA0`), у порта — актом
    /// `spawnz` по строке с пустой фазой, а строк таких в таблицах 1.8 нет. Файл ДОПИСЫВАЕТСЯ к
    /// таблице карты (замена `Scripts/Spawn/<уровень>.txt` целиком тащила бы данные игры в
    /// поставку и спорила бы с переводчиком). Загрузочный проход строк с пустой фазой не ставит —
    /// на заселение уровня файл не влияет. Нет файла — пусто; битый — пусто и строка в журнал.
    pub(super) fn scripted_spawn_rows(&self) -> Vec<crate::logic::spawn::SpawnEntry> {
        let path = format!("Scripts/Spawn/scripted/{}.txt", self.level.name);
        let Some(bytes) = self.level.assets.read_bytes(&path) else {
            return Vec::new();
        };
        match crate::logic::spawn::SpawnTable::parse(&self.level.name, &bytes) {
            Ok(table) => table.entries,
            Err(error) => {
                eprintln!("kdrport level {}: {path} -- {error}", self.level.name);
                Vec::new()
            }
        }
    }

    /// [`Self::script_spawn`] с дописанными к таблице карты строками ([`ScriptedSpawn::extra_rows`]); в игре строк нет.
    pub(in crate::level::scene) fn script_spawn_with_rows(
        &mut self,
        sys_id: &str,
        extra_rows: &[crate::logic::spawn::SpawnEntry],
    ) -> usize {
        self.script_spawn_pass(sys_id, extra_rows, false)
    }

    /// Скриптовая расстановка: строки карты с пустой фазой и `sys_id` плюс `extra_rows`, а при `only_extra_rows` — только `extra_rows` ([`ScriptedSpawn::only_extra_rows`]).
    pub(in crate::level::scene) fn script_spawn_pass(
        &mut self,
        sys_id: &str,
        extra_rows: &[crate::logic::spawn::SpawnEntry],
        only_extra_rows: bool,
    ) -> usize {
        let Some(grid) = self.world.grid.as_ref() else {
            eprintln!(
                "kdrport level {}: spawnz({sys_id}) -- no grid, nothing can be seated",
                self.level.name
            );
            return 0;
        };
        let occupied = self.live_occupancy(grid);
        // Номера корпусов техники ДО спавна — чтобы после `seat_bodies` опознать новый корпус для подбора ждущего экипажа исчезнувшего носителя.
        let vehicles_before: Vec<usize> = self
            .world
            .entities
            .walk(
                registry::KIND_VEHICLE,
                registry::ANY_TEAM,
                registry::ANY_PLACE,
            )
            .map(|(number, _)| number)
            .collect();
        // Жребий — из ТОГО ЖЕ генератора, что всё остальное: у движка он один на процесс (`dword_702B40`/`dword_702B44`, `crate::logic::rng`), «зерна на проход» у скриптовой расстановки нет.
        let level_name = self.level.name.clone();
        let assets = Rc::clone(&self.level.assets);
        let system_config = self.level.system_config.clone();
        let mut rng = self.world.rng;
        let mut diagnostics = BTreeSet::new();
        let population = load_population(PopulationRequest {
            assets: &assets,
            level_name: &level_name,
            grid,
            // На этом пути не используется: `spawn_by_sys_id` сам отдаёт циклу посадки литерал `-1`, не фазу кампании.
            phase: 0,
            incoming: None,
            give: None,
            system_config: &system_config,
            scripted: Some(ScriptedSpawn {
                sys_id,
                occupied,
                extra_rows,
                only_extra_rows,
                kind_keys: &self.level.kind_keys,
                kind_base: self.world.prepared.character_kinds.len(),
                clip_caches: &self.level.clip_caches,
                tables: &mut self.level.population_tables,
            }),
            rng: &mut rng,
            diagnostics: &mut diagnostics,
            // `incoming` здесь `None`, тела отряда не читаются — реестр передаётся ради единой подписи.
            registry: &self.world.entities,
            // На этом пути пятого правила в списке нет (`spawnz`), счётчики не читаются и не пишутся — синглтон ради единой подписи.
            kills: &mut crate::logic::kills::Kills::new(),
            // На скриптовом проходе полосы нет, счёт не важен — оба аргумента ради единой подписи.
            living_at_spawn_start: 0,
            progress: &mut ignore_load_progress,
            restore: None,
        });
        self.world.rng = rng;
        for diagnostic in diagnostics {
            eprintln!("kdrport level {level_name}: spawnz({sys_id}): {diagnostic}");
        }
        let placed = population.placements.len();
        if placed == 0 {
            // Не ошибка, оригинал её не сообщает: `sys_id`, которого нет в таблице карты (или только с ячейкой фазы), ничего не ставит (recon 09 §4.3).
            eprintln!("kdrport level {level_name}: spawnz({sys_id}) -- 0 bodies");
            return 0;
        }
        // Номера видов прохода уже в общей нумерации уровня (проход начал с [`LevelData::kind_keys`] и продолжил счёт с `character_kinds.len()`): знакомая уровню модель вернулась СВОИМ видом, смещать нечего.
        // Смещается только номер рисуемого тела — тот же приём, что при загрузке уровня (`character_offset` в `absorb_population`).
        let character_offset = self.world.prepared.characters.len();
        let placements: Vec<Option<PopulationPlacement>> =
            population.placements.into_iter().map(Some).collect();
        // `or_insert` оставляет вид, который сцена уже выдаёт; при общей нумерации он и так тот же.
        for (model, kind) in population.prop_kinds {
            self.level.prop_kinds.entry(model).or_insert(kind);
        }
        // Облики людей скриптового прохода: уровню уже известный человек остаётся при своих видах (как у `prop_kinds` выше).
        for (person, kinds) in population.person_skin_kinds {
            self.level.person_skin_kinds.entry(person).or_insert(kinds);
        }
        match self
            .world
            .prepared
            .clone()
            .append_population(population.kinds, population.characters)
        {
            Ok(prepared) => {
                self.world.prepared = prepared;
                // Новые виды прохода — в общий словарь уровня: следующий `spawnz` той же модели сведётся к ним.
                self.level.kind_keys = population.kind_keys;
            }
            Err(error) => {
                // Скин, который GPU-слой отверг, — не повод терять тела: они стоят, ходят и стреляют от записей реестра, нет только картинки. Диагностируется.
                eprintln!(
                    "kdrport level {level_name}: spawnz({sys_id}): the placed bodies cannot be drawn: {error}"
                );
            }
        }
        let pass_drawn: Vec<Option<usize>> = population
            .drawn
            .into_iter()
            .map(|slot| slot.map(|index| index + character_offset))
            .collect();
        load_portraits(
            &self.level.assets,
            placements.iter().flatten(),
            &mut self.ui.resources,
        );
        // Скриптовая расстановка кладёт тела в ТОТ ЖЕ общий список, что загрузка карты: у оригинала обе идут через фабрики `EntityBuilder`, кончающиеся регистрацией (`sub_516E90`).
        // Номера выдаёт тот же реестр, ПЕРВЫЕ СВОБОДНЫЕ (`{ДИЗ 0x516EB7..0x516ECC}`): `disappear` этой же сцены освобождает номера, они переиспользуются (меряет `logic_registry_wiring` на вступительной сцене `h_house`).
        // Тело целиком садится в свою запись одним `add`.
        let mut pass_stock = population.trader_stock;
        seat_bodies(
            &mut self.world.entities,
            &population.entities,
            placements,
            population.stance_pools,
            &pass_drawn,
            &mut pass_stock,
            // Скриптовая расстановка не возит отряд — предвыделенных слотов нет, телам достаются освободившиеся номера.
            &population.preassigned,
        );
        // Скриптовый проход разбирает виды в СВОЁМ кеше; сцена продлевает им свой, чтобы смена класса на живой карте не перечитывала разобранное.
        self.merge_clip_caches(population.clip_caches);
        // Тела на карте; картинка догоняет в следующем кадре.
        self.world.invalidate_gpu();
        self.pick_up_waiting_crew(&vehicles_before);
        self.enlist_spawned_squad_bodies();
        // Снимок движения новых тел — по живой силе и инвентарю (запись героя возвращает прокачку после постройки тела).
        self.refresh_movement_of_everyone();
        eprintln!("kdrport level {level_name}: spawnz({sys_id}) -- {placed} body(ies) seated");
        // Телеметрия headless-прогона: СПАВН по имени скриптовой расстановки.
        self.note_trace("spawn", None, None, format!("sys={sys_id} placed={placed}"));
        placed
    }

    /// Тело, поставленное строкой `team = player`, СРАЗУ боец отряда: `sub_549160` переводит `player` в сторону `4`, а отряд оригинала — это обход маской `(0x100, 4, 0x3B0000)` ([`Self::player_squad_people`]), отдельного списка нет.
    /// У порта список есть ([`World::squad`]), и переезд берёт состав из него ([`Self::carried_squad`]); тело стороны `4` вне списка переживало снос захода (младший байт `4`), но не пересаживалось и не рисовалось на новой карте — стояло на клетке ПРЕЖНЕЙ карты, за краем сетки
    /// (живой прогон: Джоб, возвращённый сценой тюрьмы `spawnz(job) & force_add_hero(job)`, на `lift` невидим, клик по нему роняет поиск пути). `force_add_hero` до списка не доходил: [`Self::squad_add`] отказывает телу, уже стоящему на стороне игрока.
    pub(in crate::level::scene) fn enlist_spawned_squad_bodies(&mut self) {
        let unlisted: Vec<usize> = self
            .player_squad_people()
            .map(|(number, _)| number)
            .filter(|number| {
                !self
                    .world
                    .squad
                    .members
                    .iter()
                    .any(|member| member.body == Some(*number))
            })
            .collect();
        for number in unlisted {
            let placement = self.body(number);
            let member = crate::logic::squad::SquadMember {
                person: placement.sys_name.clone(),
                label: placement.label.clone(),
                items: Vec::new(),
                gait: placement.gait,
                stance: placement.stance,
                body: Some(number),
            };
            eprintln!(
                "kdrport level {}: spawnz seated #{number} {:?} on the player side -- a squad member",
                self.level.name, member.person
            );
            self.world.squad.members.push(member);
        }
    }

    /// Кеши клипов скриптового прохода дописываются в кеши сцены.
    pub(super) fn merge_clip_caches(&mut self, caches: ClipCaches) {
        for (key, pool) in caches.pools {
            self.level.clip_caches.pools.insert(key, pool);
        }
        for (key, clip) in caches.clips {
            self.level.clip_caches.clips.insert(key, clip);
        }
        for (key, species) in caches.species {
            self.level.clip_caches.species.insert(key, species);
        }
    }

    /// Первый заспавненный корпус техники забирает ждущих пассажиров исчезнувшего носителя.
    pub(super) fn pick_up_waiting_crew(&mut self, vehicles_before: &[usize]) {
        // Если этим же скриптовым прогоном «уехал» носитель (`disappear` положил экипаж в [`World::respawn_crew`]), первый заспавненный корпус техники ЗАБИРАЕТ ждущих пассажиров:
        // трамвай телепортируется `disappear(city_bus_02) & spawnz(city_bus_02a)`, боец «едет» с ним (фигуры остаются запаркованными, выделение и HUD не меняются). FIFO: порядок `spawnz` в акте = порядку `disappear`.
        if !self.world.respawn_crew.is_empty() {
            let new_hull = self
                .world
                .entities
                .walk(
                    registry::KIND_VEHICLE,
                    registry::ANY_TEAM,
                    registry::ANY_PLACE,
                )
                .map(|(number, _)| number)
                .find(|number| !vehicles_before.contains(number));
            if let Some(hull) = new_hull {
                if let Some(waiting) = self.world.respawn_crew.first().cloned() {
                    let boarded = waiting.passengers.len();
                    let mut missed = Vec::new();
                    for &passenger in &waiting.passengers {
                        if self.try_body(passenger).is_some() && self.board_carrier(hull, passenger)
                        {
                            continue;
                        }
                        missed.push(passenger);
                    }
                    if missed.is_empty() {
                        self.world.respawn_crew.remove(0);
                    } else {
                        self.world.respawn_crew[0].passengers = missed;
                    }
                    eprintln!(
                        "kdrport level {}: respawned hull #{hull} picked up {boarded} waiting \
                         passenger(s) of a vanished carrier ({} still waiting)",
                        self.level.name,
                        self.world
                            .respawn_crew
                            .iter()
                            .map(|crew| crew.passengers.len())
                            .sum::<usize>()
                    );
                }
            }
        }
    }

    /// Отношения, поставленные скриптом, воспроизводятся поверх только что разобранного `alignment.txt` уровня (контракт §4).
    /// Тихий resync: строк в ленту не пишет — ставит [`alignment::Alignment::set_relation`] напрямую, минуя `Self::set_alignment` и слушателя строк `sub_510CB0`. У оригинала менеджер `sub_576080()` глобален и ДЕРЖИТ отношение, при входе на уровень ничего не перезаписывается.
    /// Воспроизводить у оригинала нечего (`sub_577D30` пишет в глобал `sub_576080()`, «отношения переживают уровень»); порт перечитывает `Scripts/Logic/alignment.txt` на КАЖДОЙ загрузке ([`load_population`]) и забыл бы каждый `alignment(...)` кампании на первой двери,
    /// поэтому кампания хранит журнал ([`crate::logic::campaign::Campaign::alignment_overrides`]), а это возвращает его по порядку записи.
    pub(in crate::level::scene) fn replay_alignment_overrides(&mut self) {
        let overrides =
            crate::logic::campaign::peek(|campaign| campaign.alignment_overrides().to_vec())
                .unwrap_or_default();
        if overrides.is_empty() {
            return;
        }
        for (a, b, relation) in &overrides {
            self.world.alignment.set_relation(a, b, *relation);
        }
        eprintln!(
            "kdrport level {}: {} script-set faction relation(s) replayed over alignment.txt",
            self.level.name,
            overrides.len()
        );
    }

    /// Изъять ОДИН экземпляр вида+имени (`sub_628FA0`: первое совпадение — слот освобождается, предмет уничтожается); порядок тел — порядок реестра сущностей оригинала.
    /// Скан идёт и по переносимым слотам ([`Inventory::iter_items_outside`](crate::logic::death::Inventory::iter_items_outside)): установленное в гнезде (группа 6) — часть тела, Тейкер его не трогает.
    pub(in crate::level::scene) fn take_thing_from_squad(
        &mut self,
        wanted: &crate::logic::carried::Carried,
    ) -> bool {
        let numbers = self.body_numbers().collect::<Vec<_>>();
        for number in numbers {
            let Some(body) = self.try_body(number) else {
                continue;
            };
            if squad::side_of(&body.team) != TargetSide::Player {
                continue;
            }
            let slot = body
                .inventory
                .iter_items_outside(crate::logic::death::Group::Implants)
                .find(|(_, thing)| crate::logic::bring::carried_matches(thing, wanted))
                .map(|(slot, _)| slot);
            let Some(slot) = slot else { continue };
            if let Some(body) = self.try_body_mut(number) {
                if body.inventory.take(slot).is_some() {
                    return true;
                }
            }
        }
        false
    }
}
