//! Мост скриптового мира: `impl ScriptWorld for GameScene` и вспомогательные входы.

use crate::level::scene::*;

/// Порт-онли швы и хелперы bring-тракта: методы [`GameScene`] (не [`ScriptWorld`]), их зовут только сцена и приёмка.
impl GameScene {
    /// `spawnz(X)` ≙ слот 12 спавнера `sub_54B490`, вход `PoL::SpawnAct::execute` (`sub_630730`), единственный вызывающий в бинаре. Возвращает, сколько тел поставлено.
    /// Садятся все строки трёх секций с ПУСТОЙ ячейкой `phase` и `sys_id` = `sys_id`, с `quantity` таблицы ([`crate::logic::spawn_runtime::spawn_by_sys_id`]: оба фильтра, без масштаба сложности и вето «убит раньше»).
    /// `[ДАН]` `h_house` несёт `specops` ДВАЖДЫ — `spawnz(specops)` ставит СЕМЬ тел за вызов.
    ///
    /// # Чем должно стать тело, чтобы существовать
    ///
    /// `PlacedCharacter` — ещё не тело порта: нужны [`PopulationPlacement`] (статы, карманы, пулы из `people.txt`/`tech.txt`), рисуемый [`PlacedCharacterInstance`] со скином и клипами, пулы клипов стоек и портрет игрока.
    /// Всё это работа [`load_population`] по таблицам, которые её не переживают, поэтому для одного прохода вся функция запускается заново ([`ScriptedSpawn`]), а результат ДОПИСЫВАЕТСЯ.
    /// `R4a1`: номера новым телам даёт РЕЕСТР — первые свободные от единицы (`[ДИЗ 0x516EB7..0x516ECC]`); освобождённый `disappear` номер выдаётся заново, номера стоящих тел не двигаются.
    /// Рисуемые фигуры смещаются на длину списка, в который попадают (`PreparedLevel::characters` — своя нумерация, перевод — [`Self::drawn_body`]).
    /// Сброс [`Self::gpu`] выводит их на экран: следующий [`GpuScene::render`] пересобирает GPU-уровень из правленого [`Self::prepared`], не чаще раза за кадр.
    pub(in crate::level::scene) fn script_spawn(&mut self, sys_id: &str) -> usize {
        let Some(grid) = self.grid.as_ref() else {
            eprintln!(
                "kdr level {}: spawnz({sys_id}) -- no grid, nothing can be seated",
                self.level_name
            );
            return 0;
        };
        let occupied = self.live_occupancy(grid);
        // Номера корпусов техники ДО спавна — чтобы после `seat_bodies` опознать новый корпус для подбора ждущего экипажа исчезнувшего носителя.
        let vehicles_before: Vec<usize> = self
            .entities
            .walk(
                registry::KIND_VEHICLE,
                registry::ANY_TEAM,
                registry::ANY_PLACE,
            )
            .map(|(number, _)| number)
            .collect();
        // Жребий — из ТОГО ЖЕ генератора, что всё остальное: у движка он один на процесс (`dword_702B40`/`dword_702B44`, `crate::logic::rng`), «зерна на проход» у скриптовой расстановки нет.
        let level_name = self.level_name.clone();
        let assets = Rc::clone(&self.assets);
        let system_config = self.system_config.clone();
        let mut rng = self.rng;
        let mut diagnostics = BTreeSet::new();
        let population = load_population(
            &assets,
            &level_name,
            grid,
            // На этом пути не используется: `spawn_by_sys_id` сам отдаёт циклу посадки литерал `-1`, не фазу кампании.
            0,
            None,
            None,
            &system_config,
            Some(ScriptedSpawn { sys_id, occupied }),
            &mut rng,
            &mut diagnostics,
            // `incoming` здесь `None`, тела отряда не читаются — реестр передаётся ради единой подписи.
            &self.entities,
            // На этом пути пятого правила в списке нет (`spawnz`), счётчики не читаются и не пишутся — синглтон ради единой подписи.
            &mut crate::logic::kills::Kills::new(),
            // На скриптовом проходе полосы нет, счёт не важен — оба аргумента ради единой подписи.
            0,
            &mut ignore_load_progress,
        );
        self.rng = rng;
        for diagnostic in diagnostics {
            eprintln!("kdr level {level_name}: spawnz({sys_id}): {diagnostic}");
        }
        let placed = population.placements.len();
        if placed == 0 {
            // Не ошибка, оригинал её не сообщает: `sys_id`, которого нет в таблице карты (или только с ячейкой фазы), ничего не ставит (recon 09 §4.3).
            eprintln!("kdr level {level_name}: spawnz({sys_id}) -- 0 bodies");
            return 0;
        }
        // Те же два смещения, что при загрузке уровня (блок `kind_offset`/`character_offset` в `load_from_bytes_with_trace_and_phase_and_incoming`).
        let kind_offset = self.prepared.character_kinds.len();
        let character_offset = self.prepared.characters.len();
        let mut placements: Vec<Option<PopulationPlacement>> =
            population.placements.into_iter().map(Some).collect();
        if kind_offset > 0 {
            for placement in placements.iter_mut().flatten() {
                placement.drawn_prop_kind = placement.drawn_prop_kind.map(|k| k + kind_offset);
            }
        }
        // Скриптовый проход разрешил свои виды из пустого кеша, поэтому уже известная уровню модель возвращается со вторым, свежим индексом. `or_insert` оставляет тот, что сцена уже выдаёт:
        // оба рисуют один `.SKIN`, а по старому измерен каждый `drawn_prop_kind` на карте.
        for (model, kind) in population.prop_kinds {
            self.prop_kinds.entry(model).or_insert(kind + kind_offset);
        }
        match self
            .prepared
            .clone()
            .with_characters(population.kinds, population.characters)
        {
            Ok(prepared) => self.prepared = prepared,
            Err(error) => {
                // Скин, который GPU-слой отверг, — не повод терять тела: они стоят, ходят и стреляют от записей реестра, нет только картинки. Диагностируется.
                eprintln!(
                    "kdr level {level_name}: spawnz({sys_id}): the placed bodies cannot be drawn: {error}"
                );
            }
        }
        let pass_drawn: Vec<Option<usize>> = population
            .drawn
            .into_iter()
            .map(|slot| slot.map(|index| index + character_offset))
            .collect();
        load_portraits(
            &self.assets,
            placements.iter().flatten(),
            &mut self.ui_resources,
        );
        // Скриптовая расстановка кладёт тела в ТОТ ЖЕ общий список, что загрузка карты: у оригинала обе идут через фабрики `EntityBuilder`, кончающиеся регистрацией (`sub_516E90`).
        // `R4a1`: номера выдаёт тот же реестр, ПЕРВЫЕ СВОБОДНЫЕ (`[ДИЗ 0x516EB7..0x516ECC]`): `disappear` этой же сцены освобождает номера, они переиспользуются (меряет `logic_registry_wiring` на вступительной сцене `h_house`).
        // `R4a2`: тело целиком садится в свою запись одним `add`.
        let mut pass_stock = population.trader_stock;
        seat_bodies(
            &mut self.entities,
            &population.entities,
            placements,
            population.stance_pools,
            &pass_drawn,
            &mut pass_stock,
            // `R8`: скриптовая расстановка не возит отряд — предвыделенных слотов нет, телам достаются освободившиеся номера.
            &population.preassigned,
        );
        // Скриптовый проход разбирает виды в СВОЁМ кеше; сцена продлевает им свой, чтобы смена класса на живой карте не перечитывала разобранное.
        for (key, pool) in population.clip_caches.pools {
            self.clip_caches.pools.insert(key, pool);
        }
        for (key, clip) in population.clip_caches.clips {
            self.clip_caches.clips.insert(key, clip);
        }
        for (key, species) in population.clip_caches.species {
            self.clip_caches.species.insert(key, species);
        }
        // Тела на карте; картинка догоняет в следующем кадре.
        self.gpu = None;
        // Если этим же скриптовым прогоном «уехал» носитель (`disappear` положил экипаж в [`Self::respawn_crew`]), первый заспавненный корпус техники ЗАБИРАЕТ ждущих пассажиров:
        // трамвай телепортируется `disappear(city_bus_02) & spawnz(city_bus_02a)`, боец «едет» с ним (фигуры остаются запаркованными, выделение и HUD не меняются). FIFO: порядок `spawnz` в акте = порядку `disappear`.
        if !self.respawn_crew.is_empty() {
            let new_hull = self
                .entities
                .walk(
                    registry::KIND_VEHICLE,
                    registry::ANY_TEAM,
                    registry::ANY_PLACE,
                )
                .map(|(number, _)| number)
                .find(|number| !vehicles_before.contains(number));
            if let Some(hull) = new_hull {
                if let Some(waiting) = self.respawn_crew.first().cloned() {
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
                        self.respawn_crew.remove(0);
                    } else {
                        self.respawn_crew[0].passengers = missed;
                    }
                    eprintln!(
                        "kdr level {}: respawned hull #{hull} picked up {boarded} waiting \
                         passenger(s) of a vanished carrier ({} still waiting)",
                        self.level_name,
                        self.respawn_crew
                            .iter()
                            .map(|crew| crew.passengers.len())
                            .sum::<usize>()
                    );
                }
            }
        }
        eprintln!("kdr level {level_name}: spawnz({sys_id}) -- {placed} body(ies) seated");
        // Телеметрия headless-прогона: СПАВН по имени скриптовой расстановки.
        self.note_trace("spawn", None, None, format!("sys={sys_id} placed={placed}"));
        placed
    }

    /// Отношения, поставленные скриптом, воспроизводятся поверх только что разобранного `alignment.txt` уровня (контракт §4).
    /// Тихий resync: строк в ленту не пишет — ставит [`alignment::Alignment::set_relation`] напрямую, минуя [`Self::set_alignment`] и слушателя строк `sub_510CB0`. У оригинала менеджер `sub_576080()` глобален и ДЕРЖИТ отношение, при входе на уровень ничего не перезаписывается.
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
            self.alignment.set_relation(a, b, *relation);
        }
        eprintln!(
            "kdr level {}: {} script-set faction relation(s) replayed over alignment.txt",
            self.level_name,
            overrides.len()
        );
    }

    /// Изъять ОДИН экземпляр вида+имени (`sub_628FA0`: первое совпадение — слот освобождается, предмет уничтожается); порядок тел — порядок реестра сущностей оригинала.
    /// Скан идёт и по переносимым слотам ([`Inventory::iter_items_outside`]): установленное в гнезде (группа 6) — часть тела, Тейкер его не трогает.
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

// Единственная настоящая реализация взгляда скрипта на мир.

/// Мост скрипта к миру: сцена ЕСТЬ мир ([`GameScene::pump_campaign`] отдаёт `self` вниз).
/// ≙ глобалы, через которые акты оригинала достают уровень: реестр сущностей (`sub_5C6A50`), спавнер (`dword_70FD74`), менеджер фракций (`sub_576080`), ростер (`sub_5CA090`), менеджер экранов (`dword_70D3F4`); у порта вместо глобалов — `GameScene`.
impl crate::logic::pol::world::ScriptWorld for GameScene {
    /// ≙ слот 12 спавнера `sub_54B490`, см. [`GameScene::script_spawn`].
    fn spawn_by_sys_id(&mut self, sys_id: &str) -> usize {
        self.script_spawn(sys_id)
    }

    /// ≙ `PoL::DisappearAct` `0x633460`: `while (e = sub_5C6A50(X)) sub_5C6960(e);` — ЦИКЛ: уходит КАЖДОЕ тело с этим `sys_id` (на `h_house` `disappear(controller)` берёт и лёгкого, и среднего).
    /// Это не смерть (`recon-script-09` §5): ни события смерти, ни трупа, ни записи в списках убитых.
    /// `R4a2`: исчезнувшее тело исчезает ПО-НАСТОЯЩЕМУ: `[ПСК 0x51F590]` удаление из реестра обнуляет слот и тут же зовёт удаляющий деструктор (`[ДИЗ 0x51F5C2: mov dword [eax+edx*4],0]`, `[ДИЗ 0x51F5CD: call [eax]]`); «отцепить, но оставить жить» нет.
    /// После глагола слот свободен, тела нет, обращение по прежнему номеру отвечает «нет такого». Смерти это НЕ касается: там тело только помечается, разбирают `R4b`/`R4c`.
    /// Имя, которого никто не носит, ничего не снимает и не ошибка — цикл оригинала просто не стартует.
    fn disappear(&mut self, sys_id: &str) -> usize {
        let bodies: Vec<usize> = self
            .bodies()
            .filter(|(_, placement)| placement.sys_name == sys_id && !placement.is_gone())
            .map(|(number, _)| number)
            .collect();
        // Наглядная часть снимается ПЕРВОЙ, как у оригинала: `[ДИЗ 0x5C69DF..0x5C69F3]` `sub_5C6960` зовёт `sub_5164E0` (→ `sub_546430`, снять узел со сцены) вплотную перед `sub_51F590`.
        // ⚠️ У СМЕРТИ этой пары нет — узел остаётся и становится трупом (`undraw_bodies`). У порта порядок ещё и обязателен: рисуемый индекс лежит в записи, после `erase` спрашивать было бы не у кого.
        self.undraw_bodies(&bodies);
        // Из ОБЩЕГО СПИСКА тело уходит по-настоящему: `PoL::DisappearAct` (`0x633460`) зовёт `sub_5C6960`, а тот — `sub_51F590`: слот обнуляется, соседи не сдвигаются, номера других тел не меняются.
        // Обход и удаление — ОДНИМ проходом, как групповой снос движка (`sub_50B960`): шаг делается ПОСЛЕ обнуления текущего слота (реестр между шагами никем не занят — ради этого курсор значение).
        // У ИСЧЕЗАЮЩЕГО носителя экипаж не выбрасывается сразу: трамвай china_town «ездит» телепортом `_bus_turn.act` (`disappear`+`spawnz` одним триггером), владелец ждёт от «уехал» ЕЗДУ, а не высадку на месте.
        // ОТСТУПЛЕНИЕ: оригинал бросает экипаж «в никуда» (поле носителя висит на удалённой сущности, фигуры скрыты навсегда); порт держит пассажиров «в пути» ([`RespawnCrew`]): первый `spawnz` техники в том же прогоне очереди забирает их в новый корпус,
        // иначе [`GameScene::pump_campaign`] видимо выбросит остаток вокруг СТАРОГО места — путь гибели носителя (`sub_5824F0` → `[ДИЗ 0x582666]`).
        for &number in &bodies {
            if self.crew_count_of(number) == 0 {
                continue;
            }
            let (hex, rings) = {
                let placement = self.body(number);
                (placement.hex, placement.footprint_rings)
            };
            let passengers: Vec<usize> = self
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
                "kdr level {}: disappear #{number} carries {} passenger(s) -- waiting for the \
                 respawned hull (sub_5824F0's drop is the fallback, not the first move)",
                self.level_name,
                passengers.len()
            );
            // Дедлайн фолбэка: 2 с игрового времени — запас поверх межкадровых разрывов листьев одного акта (обычно 1–2 кадра по 16–50 мс).
            self.respawn_crew.push(RespawnCrew {
                hex,
                rings,
                passengers,
                due_tick: self.trace_tick.saturating_add(120),
            });
        }
        // Уходящие пассажиры слезают с носителей ДО удаления ([`Self::leave_any_carrier`]).
        for &number in &bodies {
            self.leave_any_carrier(number);
        }
        let mut cursor =
            self.entities
                .begin(registry::ANY_KIND, registry::ANY_TEAM, registry::ANY_PLACE);
        while let Some(slot) = cursor.slot() {
            if bodies.contains(&slot) {
                self.entities.erase(slot);
            }
            cursor.step(&self.entities);
        }
        if self.selected.is_some_and(|index| bodies.contains(&index)) {
            self.selected = None;
        }
        for &number in &bodies {
            self.forget_body_number(number);
        }
        eprintln!(
            "kdr level {}: disappear({sys_id}) -- {} body(ies) taken off the level",
            self.level_name,
            bodies.len()
        );
        bodies.len()
    }

    /// ≙ `PoL::DestructAct` `0x630D10`: `ExpMan` слот 6 `(имя, 10000.0f)` — дескриптор с `radius = 0` ([`crate::logic::pol::act_entity::DESTRUCT_DAMAGE`], константа декоративна:
    /// нулевой радиус снимает с цели сравнение с прочностью, см. [`objects::LevelObjects::smash_unconditionally`] про сверку с кэшем `sub_430BD0`) ⇒ разрушить объект по имени.
    /// Обычный путь — [`Self::destroy_object`] с фильтром фазы 2, как у взрыва (первая destructible-запись имени, не разрушенная ранее); возврат (центр AABB) игнорируется.
    /// Сцена спасения Томаса: если путь отказал ПО ПРОЧНОСТИ (запись без `hitpoints`/`crushtype`: `depot01a` на freezone — решётчатая дверь `usekey=picklock`, единственный способ выпустить Томаса, `__sys.act:131`),
    /// script-причина всё равно разрушает: скрыть дроу записи, освободить её гексы, взвести `+400`. Шаги (2)–(3) повторяют хвост [`Self::destroy_object`] (туда лезть нельзя — зона параллельной правки выстрела);
    /// эффекты/звук не нужны: материал не задан. `[ДАН]` глагол встречается 15 раз в пяти поставочных `.act` (depot01a, robot01–12, fence_gates, barrier_things, delichi_lift_4).
    fn destruct(&mut self, name: &str) {
        if let Some(centre) = self.destroy_object(name, "script", None) {
            eprintln!(
                "kdr level {}: destruct({name}) -- разрушен, центр {centre:?}",
                self.level_name
            );
            return;
        }
        // Обычный путь отказал: различаем «уже разрушена» (одноразовость +400, повтор ничего не делает, как у оригинала) от «не прошла по прочности».
        if self.level_objects.is_destroyed(name) {
            eprintln!(
                "kdr level {}: destruct({name}) -- уже разрушена, повтор ничего не делает",
                self.level_name
            );
            return;
        }
        let Some(placement) = self.level_objects.smash_unconditionally(name) else {
            eprintln!(
                "kdr level {}: destruct({name}) -- записи с таким именем на карте нет",
                self.level_name
            );
            return;
        };
        // Та же память карт, что у взрыва.
        crate::logic::destroyed_memory::record_destroyed(&self.level_name, name);
        let object = self
            .level_objects
            .get(placement)
            .expect("индекс из smash_unconditionally всегда валиден");
        let crush = object.crush_type;
        let at = [object.world.0[12], object.world.0[13], object.world.0[14]];
        // (2) Скрыть меш — приём хвоста destroy_object: опустошить геометрию дроу разрушенной записи в слепке и пересобрать уровень следующим кадром.
        let draw_indices: Vec<usize> = self
            .object_draws
            .get(&placement)
            .into_iter()
            .flatten()
            .copied()
            .collect();
        let mut hidden = 0;
        if !draw_indices.is_empty() {
            let draws = Arc::make_mut(&mut self.prepared.draws);
            for draw_index in &draw_indices {
                draws[*draw_index].indices.clear();
                hidden += 1;
            }
        }
        self.gpu = None;
        // (3) Освободить гексы, если объект их держит в реестре проходимости; когда реестр отвечает мимо (клетка зовётся иначе, чем размещение) — ПО СЛЕДУ РАЗМЕЩЕНИЯ:
        // AABB (или центр+кольцо без `box_size`) → гексы → [`doors::write_edges`] с open=true. Кейс: `destruct(depot01a)` на freezone — клетка (4,26) несёт `ManObjName:griddoor` (флаг 1, реестр),
        // размещение зовётся `depot01a`, lookup по имени пуст, `force_open` молчит, путь Томаса (377 → 1477) стоял запертым (run.log:2786). Вокруг решётки ПРОХОДНО (рёбра (4,26) нулевые, [ПСК] волной);
        // запечатку ставит реестр на загрузке, поднять её — та же запись открытых рёбер `sub_437170`, что у ForceOpen.
        let mut traced_cells: Vec<(usize, usize)> = Vec::new();
        let mut placement_traced = 0usize;
        if let Some(grid) = self.sealed_grid.as_ref() {
            traced_cells = placement_trace_cells(grid, object);
        }
        if let Some(grid) = self.sealed_grid.as_mut() {
            let opened_by_name = !self.doors.cells().cells(name).is_empty() && {
                let opened = self.doors.force_open(name, grid.door_edges_mut());
                if opened {
                    self.grid_overlay_dirty = true;
                    eprintln!(
                        "kdr level {}: разрушение {name:?} освободило его гексы (sub_4368E0)",
                        self.level_name
                    );
                }
                opened
            };
            if !opened_by_name && !traced_cells.is_empty() {
                doors::write_edges(grid.door_edges_mut(), &traced_cells, true);
                self.grid_overlay_dirty = true;
                placement_traced = traced_cells.len();
                eprintln!(
                    "kdr level {}: destruct({name}) -- реестр по имени молчит; запечатка снята \
                     ПО СЛЕДУ РАЗМЕЩЕНИЯ: {} гекс(ов) {traced_cells:?} (sub_437170, open)",
                    self.level_name,
                    traced_cells.len(),
                );
            }
        }
        eprintln!(
            "kdr level {}: destruct({name}) -- script-разрушение без прочности: материал \
             {crush:?}, центр {at:?}, скрыто дроу {hidden}",
            self.level_name
        );
        self.note_trace(
            "object_smash",
            None,
            None,
            format!(
                "name={name} crush={crush:?} script=no_strength placement_trace_cells=\
                 {placement_traced}"
            ),
        );
    }

    /// ≙ `PoL::DoorAct::start` `0x62FFA0`: найти объект уровня, проверить свойство двери, двинуть, взять ДЛИТЕЛЬНОСТЬ у самой двери.
    /// Длительность = `возврат SetOpen − t` ([ДИЗ 0x62FFA0: `+24 = v9 - v8`]), возврат = `max(длительность_детали × Δфазы) + t + 0.2` ([ДИЗ 0x426740..0x4267E8], константа [ДАН 0x6833C0]; длительность детали — из дорожек `.mllev`, [ДАН]).
    /// Скрипт зовёт СЛОТ 4 (`SetOpen`, `sub_426670`), а не Toggle: состояние ставится ЯВНО (`bool = фаза > 0.5`), дверь в просимом состоянии не инвертируется — едет ноль фазы и хвостовые `0.2`
    /// (`sub_426BD0` при `|target − phase| < 0.001` движение не заводит). Неизвестное имя — `0.0`: `+24` остаётся нулём конструктора, акт кончается на первом `update`.
    /// Рёбра пишутся в ЗАПЕЧАТАННУЮ таблицу ([`Self::sealed_grid`], `SealedGrid::door_edges_mut`), на которой `start_move_to_cursor` строит [`crate::logic::path::PassField`] и отвечает «hex N is unreachable»:
    /// клик-путь ([`Self::apply_object_use`]) и взрыв ([`Self::blow_doors_open`]) пишут туда же; запись в сырую [`Self::grid`] (копию для `-entry N`) ничего не меняла, «открытая» катсценой дверь оставалась стеной.
    /// `sub_4370A0` оригинала пишет в ЕДИНСТВЕННУЮ таблицу клеток, у порта их две, живая — запечатанная. Успех поднимает [`Self::grid_overlay_dirty`] (перерисовка слоя проходимости, как у взрыва).
    /// Память кампании ([`crate::logic::door_memory`], «уже употреблено») скриптовая дверь НЕ наполняет: дерево 1 `levels.dat` пишет только `sub_57A960`, чей единственный вызывающий — клик-употребление `sub_56FE80`;
    /// иначе катсценная дверь ожила бы уже ОТКРЫТОЙ при повторном входе (дверь бара).
    fn door(&mut self, name: &str, open: bool) -> f32 {
        let key = name.to_ascii_lowercase();
        let Some(grid) = self
            .sealed_grid
            .as_mut()
            .map(crate::logic::hex::SealedGrid::door_edges_mut)
        else {
            eprintln!("kdr level {}: {name}: no grid, no doors", self.level_name);
            return 0.0;
        };
        let now = self.clock_seconds;
        let Some(seconds) = self.doors.set_open(&key, grid, open, now) else {
            eprintln!(
                "kdr level {}: {}({name}) -- no such door on this map",
                self.level_name,
                if open { "open" } else { "close" }
            );
            return 0.0;
        };
        self.grid_overlay_dirty = true;
        eprintln!(
            "kdr level {}: {}({name}) -- {} ({seconds:.3}s, sub_4367F0)",
            self.level_name,
            if open { "open" } else { "close" },
            if seconds > doors::MOVE_TAIL_SECONDS {
                "moving"
            } else {
                "already in place, tail only"
            }
        );
        // Телеметрия headless-прогона: скриптовая дверь поехала (или уже стояла); актёра у акта нет, `actor` пустой.
        self.note_trace(
            "door",
            None,
            None,
            format!("name={key} open={open} move_seconds={seconds:.3}"),
        );
        seconds
    }

    /// Делитель `exp(N)` — см. [`GameScene::experience_recipients`].
    fn squad_size(&self) -> usize {
        self.experience_recipients().len()
    }

    /// ≙ цикл раздачи `sub_526A20` плюс `sub_514190`: по числу на бойца в порядке отряда, в живой пул и через половину повышения уровня `sub_514190` ([`crate::logic::experience::Experience::give`]).
    /// Деление — [`crate::logic::pol::act_world::split_experience`] (с арифметикой оригинала, включая знаковую ошибку). Тело без пула опыта (машина, торговец) получателем быть не может: фильтр держится [`Section::People`].
    fn grant_experience(&mut self, per_member: &[i32]) {
        let recipients = self.experience_recipients();
        let thresholds = self.level_thresholds.clone();
        for (&index, &share) in recipients.iter().zip(per_member) {
            let rise = self
                .try_body(index)
                .map_or(0, |placement| placement.levelup_rise);
            let Some(placement) = self.try_body_mut(index) else {
                continue;
            };
            let Some(pool) = placement.experience.as_mut() else {
                continue;
            };
            // ≙ [0x5141EA]: раздача за убийство (главный вход) — cue 25 на подъёме.
            let raised = pool.give(&thresholds, share, rise);
            self.play_levelup_if_raised(raised);
        }
        eprintln!(
            "kdr level {}: exp -- {:?} handed to {} fighter(s)",
            self.level_name,
            per_member,
            recipients.len().min(per_member.len())
        );
    }

    /// ≙ `PoL::GiveItemsAct` `0x6331D0` → `sub_5C6E70`: разрешить имя и применить найденную запись к вещам цели (`sub_53C890`).
    /// [ДИЗ 0x5C6E70] У имени ровно ОДИН читатель — `Scripts/Logic/item_sets.txt`: акт зовёт `sub_537C60(name, out, &index)`, имя файла — указатель `off_7040DC` = `"scripts/logic/item_sets.txt"` (данные по этому адресу в kdgame.exe);
    /// сравнивается ТОЧНО ПЕРВАЯ колонка (`char_traits<char>::compare`), копируется вторая. Единственное другое имя файла — SEH catch-функлет (0x537E09, `push off_7040E0` = `"scripts/spawn/item_sets.txt"`, resume 0x537CF1),
    /// файла которого в поставке нет. Ни одна из пяти таблиц предметов (weapons/ammunition/armors/equipment/grenades) в тракте не открывается: `give(standart_medikit)` работает, потому что ЭТО ИМЯ ТОЖЕ НАБОР (`item_sets.txt:121` → `medikit (standart_medikit)`).
    /// Промах пишет `parseThingScript: нет набора предметов <name> в item_set.xls` (`unk_698334`), акт кончается: оригинал ничего не даёт и не поднимает. Набор с неразобранным СОДЕРЖИМЫМ пишет `ошибочный набор предметов` + номер строки + позицию
    /// (`unk_698360`, `unk_698390`, `unk_6983A8`) и тоже тихо кончается; порт хранит оба класса сообщений (`ItemSets` держит неразобранные строки диагностикой, [`ItemSets::get`] их не находит).
    /// Найденное содержимое — скрипт вещей (`sub_53C890`: tolower всей строки, затем по вызову фабрики на предмет — слоты `UsualThingFactory`, куда пересылает vtable ThingsGiver 0x69AAB4). Порт гонит ту же строку через [`crate::logic::inventory::instantiate`]
    /// и отдаёт предметы цели: вещи — в [`crate::logic::death::Group::Backpack`], `money(N)` — в кошелёк отряда (деньги — СЧЁТЧИК, не предмет инвентаря; тот же путь у [`Self::debug_give_set_to`]).
    /// [ДИЗ 0x53C890 case 11 → 0x53D3F0] `info(...)` не создаёт предмета ИНВЕНТАРЯ, но не пуст: ключевое слово `info` — токен 11 лексера ([ДИЗ 0x5385D0]) → `sub_53D3F0` с `v9 = nullptr`, слот акцептора вещей не стреляет.
    /// В `sub_53D3F0` ВТОРОЙ токен — ВИД инфо (`organization`=15, `human`/`trader`/`vehicle`=12..14, вещи 0..10; вид 1/11 бросает ParseError); таблица переходов (`0x53D664`) покрывает 0..10 (слот 4 акцептора), 12..14 (слот 3), 15 (слот 2).
    /// Для `info(organization, X)` case 15 (0x53D61D) копирует `X` и зовёт слот 2 = `sub_632830`, который при цели-бойце (`sub_516670(target) == 4`) пишет `{X, flag=1}` в ГЛОБАЛЬНЫЙ реестр знаний `dword_70F5C4` (`sub_5155F0` + `sub_56E5C0`; читатели вроде `sub_590DB0` сбрасывают флаг).
    /// Так `give(database_00)` (награда квеста Тролля, `__sys.act:234`, пять `info(organization,*)`) предмета не даёт, но взводит пять записей реестра. Счётчики отчёта о награде (`sub_624500`/`sub_624520`) сидят в форвардерах ФАБРИКИ, лента `info` не видит — видимая награда `exp(100)`.
    /// ОТСТУПЛЕНИЕ: порт реестр не моделирует и пропускает `info` (инвентарные проверки теста KDR-103 с оригиналом совпадают).
    /// ⚠️ Какой КАРМАН заполняет оригинал, не установлено (раскладка держателя `sub_53C890` не дизассемблирована до имени кармана); порт кладёт в [`crate::logic::death::Group::Backpack`] — единственный неограниченный карман, выбор порта, не восстановленный факт
    fn give(&mut self, item: &str, to: Option<&str>) {
        let target = match to {
            Some(name) => self.body_by_sys_name(name),
            None => self.player_body(),
        };
        let Some(index) = target else {
            eprintln!(
                "kdr level {}: give({item}{}) -- no such body on this map",
                self.level_name,
                to.map_or_else(String::new, |name| format!(",{name}"))
            );
            return;
        };
        // [ДАН] Резолвер читает item_sets.txt (сверено по kdgame.exe): 62 из 90 различных имён `give(...)` поставочных актов — имена наборов, а НИ ОДНО из остальных 28 (мёртвые данные: `ann_letter`, `order_1`, `database_security`, …)
        // не несёт и ни одна из пяти таблиц предметов, так что откат на таблицу не сработал бы там, где оригинал молчит.
        let Some(set) = self.item_sets.get(item) else {
            let broken = self.item_sets.diagnostics().iter().any(|d| d.name == item);
            if broken {
                eprintln!(
                    "kdr level {}: give({item}) -- parseThingScript: ошибочный набор предметов \
                     <{item}> в item_sets.txt; nothing given",
                    self.level_name
                );
            } else {
                eprintln!(
                    "kdr level {}: give({item}) -- parseThingScript: нет набора предметов <{item}> \
                     в item_sets.txt; nothing given",
                    self.level_name
                );
            }
            return;
        };
        let script = set.script.clone();
        let instantiated = crate::logic::inventory::instantiate(&script, &self.item_tables);
        let mut things = Vec::with_capacity(instantiated.items.len());
        let mut money = 0i32;
        for instance in &instantiated.items {
            match instance {
                // info(...) кладёт запись в РЕЕСТР ЗНАНИЙ, не в инвентарь ≙ акцепторы ThingsGiver `sub_632800/632830/632A20`: вид записи выбирает архив и маску ([ДИЗ 0x53D3F0, таблица 0x53D664]);
                // `sub_516670(this[2]) == 4` («цель — боец») выполнено самим фактом найденного тела (`body_by_sys_name`/`player_body` отвечают только бойцами).
                // Дубль гасит сам архив (`sub_56E5C0`): счётчик изменений двигается на настоящем добавлении, «В журнал добавлена запись» молчит на повторе, как у оригинала.
                crate::logic::inventory::ItemInstance::Info { category, key } => {
                    let (side, mask) = crate::logic::handbook::info_slot(*category);
                    if self.handbook.add_info(side, key, mask) {
                        self.handbook_stamp += 1;
                        eprintln!(
                            "kdr level {}: give({item}) -- handbook + {key} ({side:?})",
                            self.level_name
                        );
                    }
                }
                other => match carried::Carried::from_instance(other) {
                    carried::Carried::Money(amount) => money += amount.unwrap_or(0),
                    thing => things.push(thing),
                },
            }
        }
        drop(instantiated);
        if money != 0 {
            let before = self.purse.amount();
            self.purse.set(before.saturating_add(money));
            eprintln!(
                "kdr level {}: give({item}) -- purse {before} -> {}",
                self.level_name,
                self.purse.amount()
            );
        }
        let level = self.level_name.clone();
        let owner = self
            .try_body(index)
            .map_or_else(String::new, |body| body.sys_name.clone());
        let Some(placement) = self.try_body_mut(index) else {
            return;
        };
        for thing in things {
            match placement
                .inventory
                .insert(crate::logic::death::Group::Backpack, thing)
            {
                Ok(slot) => eprintln!(
                    "kdr level {}: give({item}) -> {owner}, backpack slot {slot}",
                    level
                ),
                Err(_) => eprintln!(
                    "kdr level {}: give({item}) -> {owner}: the backpack refused it",
                    level
                ),
            }
        }
    }

    /// ≙ `PoL::GiveMoneyAct` `0x631A90` → `sub_52C360(n)`: `n` ПРИБАВЛЯЕТСЯ к единому кошельку отряда (`dword_70FBAC`, [`crate::logic::trade::Purse`]) — поэтому отрицательный аргумент допустим (`money(-50)` в поставочных файлах).
    /// `[ДАН]` ноль вызовов в 19 живых `.act`; слово встречается 19 раз по каталогу — файл, ставший живым, найдёт глагол рабочим.
    fn give_money(&mut self, amount: i32) {
        let before = self.purse.amount();
        self.purse.set(before.saturating_add(amount));
        eprintln!(
            "kdr level {}: money({amount}) -- purse {before} -> {}",
            self.level_name,
            self.purse.amount()
        );
    }

    /// ≙ `PoL::AlignmentAct` `0x631CD0`: писатель менеджера фракций `sub_577D30` ДВАЖДЫ, `(A,B,rel)` и `(B,A,rel)` — симметрия внутри [`Alignment::set_relation`](alignment::Alignment::set_relation).
    /// Обе записи обязательны (контракт §4): живая таблица ЭТОГО уровня отвечает ИИ «враг ли он» каждый кадр, а запись в [`Campaign::push_alignment`](crate::logic::campaign::Campaign::push_alignment) переживает карту:
    /// менеджер `sub_576080()` глобален и держит состояние (`recon-script-06` §Q5), порт перепарсивает `alignment.txt` на каждой загрузке и воспроизводит журнал ([`GameScene::replay_alignment_overrides`]).
    /// Строка в ленте (слушатель `sub_510CB0`): каждый односторонний вызов писателя, ГДЕ ОТНОШЕНИЕ РЕАЛЬНО СМЕНИЛОСЬ, печатает «{display A} - {display B} - {слово}»: гейт no-op ([ДИЗ 0x577DFD]) выше рассылки,
    /// направление с первым именем «player» гасит сам слушатель ([ПСК 0x510CB0]) — акт с игроком даёт одну строку, пара без игрока две, no-op ноль. Направление снимается ДО записи тем же читателем, каким гейтится писатель ([`alignment::Alignment::writer_relation`]).
    /// Хвост писателя ([ПСК 0x577D30: `sub_50F660(0, 9, 0)`]) перенесён — [`observers::ManagerEvent::FORCE_RELATION_CHANGED`].
    /// ОТСТУПЛЕНИЕ: у оригинала на каждое направление свой полный конвейер «печать → 0x23 → событие 9», порт печатает оба направления подряд, а 0x23 рассылает после; следа нет — подписчиков нет ни у 0x23, ни у 9.
    fn set_alignment(&mut self, a: &str, b: &str, relation: alignment::Relation) {
        // Снято ДО записи тем же читателем, каким гейтится писатель ([ДИЗ 0x577DFD]): no-op-направление ничего не печатает и события 9 не шлёт.
        let changed_ab = self.alignment.writer_relation(a, b) != relation;
        let changed_ba = self.alignment.writer_relation(b, a) != relation;
        self.alignment.set_relation(a, b, relation);
        // Телеметрия headless-прогона: ОТНОШЕНИЕ сменилось.
        self.note_trace(
            "relation",
            None,
            None,
            format!("a={a} b={b} relation={relation:?}"),
        );
        crate::logic::campaign::with(|campaign| campaign.push_alignment(a, b, relation));
        // Слушатель строк (`PrintForceRelationChange`, `sub_510CB0`) и хвост-событие 9 — по одному на ИЗМЕНИВШЕЕСЯ направление, в порядке актовых вызовов.
        if changed_ab {
            self.print_relation_change(a, b, relation);
            self.dispatch_manager_event(
                observers::ManagerEvent::FORCE_RELATION_CHANGED,
                EventArg::None,
            );
        }
        if changed_ba {
            self.print_relation_change(b, a, relation);
            self.dispatch_manager_event(
                observers::ManagerEvent::FORCE_RELATION_CHANGED,
                EventArg::None,
            );
        }
        // Хвост `sub_577D30` — `if (a2 == "player") sub_577A20(this + 4, a3)`. Писатель зовётся актом дважды, игроком может оказаться любое имя; рассылка уходит группе ВТОРОГО ([`Self::notify_player_relation_changed`]).
        if a == alignment::PLAYER_FACTION {
            self.notify_player_relation_changed(b);
        }
        if b == alignment::PLAYER_FACTION {
            self.notify_player_relation_changed(a);
        }
        eprintln!(
            "kdr level {}: alignment({a},{b},{relation:?})",
            self.level_name
        );
    }

    /// ≙ `sub_5C9640` / `sub_5CA730` на ростере `sub_5CA090()` — половина `force_` от `PoL::HeroAct`, и только она.
    fn roster_set(&mut self, sys_id: &str, allowed: bool) {
        let changed = squad::roster::with(|roster| {
            if allowed {
                roster.allow(sys_id)
            } else {
                roster.forbid(sys_id)
            }
        });
        eprintln!(
            "kdr level {}: roster {sys_id} {} (changed={changed})",
            self.level_name,
            if allowed { "allowed" } else { "struck out" }
        );
    }

    /// ≙ `sub_5C62E0` — вступление в отряд ЧЕРЕЗ проверку ростера.
    /// `[ПСК]` порядок оригинала (`recon-script-06` §6): сначала `sub_5CA0A0(name)` («есть ли имя в ростере допущенных»), затем `sub_516670(e) == 4` («это человек»), затем присоединение `sub_5C6800(player, e)`.
    /// ⇒ `add_hero(X)` для имени, которого никто не писал в ростер, молча ничего не делает — воспроизведено, не сглажено.
    /// Аналог «присоединён к игроку» у порта — ТЕАМА тела: `team == `[`squad::PLAYER_TEAM`] делает тело выбираемым, ходящим и считающимся бойцом (та же трансляция, что у [`GameScene::hack_body`] для взломанного робота).
    /// ⚠️ Новый член приходит БЕЗ `items`: [`crate::logic::squad::SquadMember::items`] хранит колонки спавн-таблицы, из которых тело ПЕРЕСТРАИВАЕТСЯ на следующей карте, а у стоящего на этой карте их уже нет — снаряжение в [`PopulationPlacement::inventory`].
    /// Скриптовый боец сохраняет всё в руках на этом уровне и переоснащается из `people.txt` на следующем. ОТСТУПЛЕНИЕ: форма порта; у оригинала путешествует сама сущность.
    fn squad_add(&mut self, sys_id: &str) -> bool {
        if !squad::roster::peek(|roster| roster.allows(sys_id)) {
            eprintln!(
                "kdr level {}: add_hero({sys_id}) -- not in the roster; nothing happens",
                self.level_name
            );
            return false;
        }
        let Some(index) = self.body_by_sys_name(sys_id) else {
            eprintln!(
                "kdr level {}: add_hero({sys_id}) -- no such body on this map",
                self.level_name
            );
            return false;
        };
        let Some(placement) = self.try_body_mut(index) else {
            return false;
        };
        if placement.section != Section::People || placement.team == squad::PLAYER_TEAM {
            return false;
        }
        // Ворота три и четыре `sub_5C62E0` в порядке оригинала: оба отказывают для скрипта МОЛЧА (акт получает `false`), но постят строку `str_res`, игрок узнаёт причину.
        let (candidate_rank, candidate_cannot_dismiss) = (placement.rank, placement.cannot_dismiss);
        if let Some(refusal) = self.join_refusal(candidate_rank, candidate_cannot_dismiss) {
            let line = str_res::format1(self.strings.get(refusal), sys_id);
            self.post_message(line);
            eprintln!(
                "kdr level {}: add_hero({sys_id}) -- refused, {refusal}",
                self.level_name
            );
            return false;
        }
        let Some(placement) = self.try_body_mut(index) else {
            return false;
        };
        // Имя подкоманды сюда НЕ пишется: вступление (`sub_5C6780 → sub_5287F0(e,4)`) контекст подкоманды УНИЧТОЖАЕТ (`[ДИЗ 0x528979] sub_51F9E0(e,0)`), а ключ стороны `4` во враждебности — литерал `"player"` со стека `sub_5767A0`, не подкоманда.
        let member = crate::logic::squad::SquadMember {
            person: placement.sys_name.clone(),
            label: String::new(),
            items: Vec::new(),
            gait: placement.gait,
            stance: placement.stance,
            // `R4a2`: боец связывается со СВОИМ телом номером сразу: тело уже на карте, вербовка его не создаёт, а переписывает младший байт слова живой записи (`sub_5287F0`) — номер известен и не изменится.
            body: Some(index),
        };
        // `R4a1b`: сторона правится ОДНОЙ дверью — строка тела и младший байт слова записи ([`GameScene::recruit_into_player_squad`], адреса `sub_5287F0` там). `R5.4`: заходит через `sub_5C6780`,
        // который ДО смены стороны спрашивает, был ли отряд пуст, и пустому отряду выделяет новичка ([`GameScene::admit_into_player_squad`]).
        self.admit_into_player_squad(index);
        self.squad.members.push(member);
        // ⛔ Портреты грузятся ОДИН РАЗ, на загрузке уровня (`load_portraits`), и только для тел, уже в команде игрока: вступивший позже скриптом боец не попадал ни в один список ресурсов
        // («у Джоба в HUD нет аватарки, и в инвентаре тоже нет»). `[ДАН]` тройка `Job.tga` / `Job_gray.tga` / `Job_dead.tga` в поставке есть.
        // Тот же класс дефекта, что «разовые пуши теряются при пересборке»: состояние, сообщённое рендеру однажды, переустанавливается в каждой точке, где мир меняется.
        // Здесь три состояния портрета нового бойца; тот же путь кормит панель бойцов, экран героя и торговли (все зовут `hud::portrait_path`).
        for state in [
            crate::level::hud::PortraitState::Normal,
            crate::level::hud::PortraitState::Gray,
            crate::level::hud::PortraitState::Dead,
        ] {
            let logical = crate::level::hud::portrait_path(sys_id, state);
            self.ensure_picture(&logical);
        }
        // И большой портрет листа персонажа — иначе у позднего бойца экран инвентаря остался бы без картинки.
        let big = crate::level::hud::hero_portrait_path(sys_id);
        self.ensure_picture(&big);
        // Реплики о пополнении: «я в деле» новичку, отклик — каждому остальному ([`Self::broadcast_teammate_voices`]). ПОСЛЕ смены команды: обход оригинала идёт по команде 4 и новичок в ней уже состоит (пропускается сравнением с самим собой).
        self.broadcast_teammate_voices(
            index,
            EntityEvent::TEAMMATE_COME,
            EntityEvent::TEAMMATE_NEW,
        );
        // [ДАН] Единственный ТЕКСТ события — уведомление `aiu_join` «`%s` в команде.». Субтитров у реплик нет: в `sounds.txt` только имена `.wav`. Имя ОТОБРАЖАЕМОЕ, как в вопросе о вербовке.
        let shown = self
            .try_body(index)
            .map(|placement| placement.display_name.clone())
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| sys_id.to_owned());
        let line = str_res::format1(self.strings.get("aiu_join"), &shown);
        self.post_message(line);
        eprintln!(
            "kdr level {}: add_hero({sys_id}) -- joined, squad is now {}",
            self.level_name,
            self.squad.len()
        );
        true
    }

    /// ≙ `sub_5C71E0(msg)` внутри `sub_5C62E0`: показать «Взять %s в команду?» и не возвращаться, пока игрок не ответил; порт возвращается сразу, ждёт акт.
    /// `[ДАН]` подпись — ключ `gqs_add_hero` из `Scripts/Logic/str_res.txt`; `%s` подставляется `replacen` (шаблон из данных `format!` не принимает).
    /// `false` — спросить не на чем (нет файла экрана): акт вступает без вопроса; у оригинала то же при `+108 == 0` (ветка `||` коротит до вступления).
    fn recruit_ask(&mut self, sys_id: &str) -> bool {
        if self.recruit_question.is_some() {
            return true;
        }
        let (width, height) = self.ui_canvas_i32();
        // `%s` — имя ОТОБРАЖАЕМОЕ, не `sys_id`: `[ПСК]` `sub_5C62E0` берёт его через `sub_52B5B0(HumanInfo)`, как подпись говорящего в окне реплики; у порта снято на размещении ([`PopulationPlacement::display_name`]).
        // Пусто — откат на `sys_id`.
        let shown = self
            .body_by_sys_name(sys_id)
            .and_then(|index| self.try_body(index))
            .map(|placement| placement.display_name.clone())
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| sys_id.to_owned());
        let sentence = self
            .strings
            .get(RECRUIT_QUESTION_KEY)
            .replacen("%s", &shown, 1);
        let Some(question) = crate::shell::question_box::QuestionBox::ask(
            &self.assets,
            &self.strings,
            sentence,
            (width, height),
        ) else {
            eprintln!(
                "kdr level {}: add_hero({sys_id}) -- нечем спросить, беру без вопроса",
                self.level_name
            );
            return false;
        };
        let assets = question.assets();
        let (pictures, fonts) = (assets.pictures, assets.fonts);
        for picture in &pictures {
            self.ensure_picture(picture);
        }
        for face in &fonts {
            self.ensure_font(face);
        }
        self.recruit_question = Some(RecruitQuestion {
            question,
            sys_id: sys_id.to_owned(),
            answer: None,
        });
        true
    }

    /// Ответ, если дан; забрав его, окно убирается (следующий `add_hero` спросит заново).
    fn recruit_answer(&mut self) -> Option<bool> {
        let answer = self.recruit_question.as_ref()?.answer?;
        self.recruit_question = None;
        Some(answer)
    }

    /// ≙ скан Finder-акта bring-задачи (`sub_629260`/`sub_629330`): несёт ли сторона игрока ПРЕДМЕТ НАБОРА `item`.
    /// Имя в `bring(item, who)` — имя набора `Scripts/Logic/item_sets.txt`; оригинал разрешает его (`sub_5C6E70`) и парсит значение вещевым парсером, КАЖДЫЙ вызов скрипта дёргает слот приёмника:
    /// `money(N)` сверяет сумму с кошельком отряда (`sub_628CB0`, знаковое `setle`), вещь — скан семи разрядов по (класс, имя-из-вызова) (`sub_628D50` → `sub_628E90`, точное `char_traits::compare`).
    /// Вопрос «Вы желаете отдать предметы?» гейтится флагом этого скана (`[ДИЗ 0x6293e8: cmp [var_1D8],0 … jz]`; `v11` — флаг Finder-акта).
    /// `false` — имени в `item_sets.txt` нет (`sub_537C60` промах: ни вопроса, ни импульса) или отряд не несёт/недоплачивает.
    /// Скан идёт по ПЕРЕНОСИМЫМ слотам ([`Inventory::iter_items_outside`]): установленный имплант (группа 6) предметом набора не считается и изъять его Тейкер не может ([`crate::logic::bring`]).
    fn squad_carries(&self, item: &str) -> bool {
        let Some(checks) = crate::logic::bring::resolve_set_checks(&self.item_sets, item) else {
            eprintln!(
                "kdr level {}: bring {item} -- имени нет в item_sets.txt, скан не состоялся",
                self.level_name
            );
            return false;
        };
        crate::logic::bring::finder_ok(&checks, self.purse.amount(), |wanted| {
            self.body_numbers()
                .filter_map(|number| self.try_body(number))
                .filter(|body| squad::side_of(&body.team) == TargetSide::Player)
                .any(|body| {
                    body.inventory
                        .iter_items_outside(crate::logic::death::Group::Implants)
                        .any(|(_, thing)| crate::logic::bring::carried_matches(thing, wanted))
                })
        })
    }

    /// ≙ `ThingsTaker` (`sub_628DF0` → `sub_628FA0`): исполнить набор БЕЗУСЛОВНО по порядку строки (`sub_6294e7`: у Taker-акта нет ни суммы, ни флага): вещевой токен изымает ПЕРВЫЙ матч из хранилищ стороны игрока (`sub_51F670` + уничтожение),
    /// `money(N)` вычитает из кошелька — изъятие ЧАСТИЧНОЕ (`sub_628CE0: sub_52BCE0() - N → sub_52F9E0`; выключатель денег гейтит только запись, [`Purse::set`]).
    fn take_from_squad(&mut self, item: &str) -> bool {
        let Some(checks) = crate::logic::bring::resolve_set_checks(&self.item_sets, item) else {
            return false;
        };
        let mut took_any = false;
        for check in checks {
            match check {
                crate::logic::bring::CarryCheck::Money(amount) => {
                    // Знаковое вычитание, как у оригинала (`sub eax, [arg]`): уход в минус кошельку не мешает — Finder при нехватке вопроса не даёт.
                    let before = self.purse.amount();
                    self.purse.set(before.wrapping_sub(amount));
                    took_any = true;
                }
                crate::logic::bring::CarryCheck::Thing(wanted) => {
                    took_any |= self.take_thing_from_squad(&wanted);
                }
            }
        }
        took_any
    }

    /// ≙ `sub_550A90(sub_5230E0("qqs_want_give_item"))` внутри `sub_629330`: «Вы желаете отдать предметы?», `[ДАН] str_res.txt:195`. Форма [`Self::recruit_ask`] без `%s`: ключ один, что бы игрок ни нёс.
    fn bring_ask(&mut self, item: &str, who: &str) -> bool {
        if self.bring_question.is_some() {
            return true;
        }
        let (width, height) = self.ui_canvas_i32();
        let Some(question) = crate::shell::question_box::QuestionBox::open(
            &self.assets,
            &self.strings,
            BRING_QUESTION_KEY,
            (width, height),
        ) else {
            return false;
        };
        let assets = question.assets();
        let (pictures, fonts) = (assets.pictures, assets.fonts);
        for picture in &pictures {
            self.ensure_picture(picture);
        }
        for face in &fonts {
            self.ensure_font(face);
        }
        eprintln!(
            "kdr level {}: bring {item} -> {who}: «{}»",
            self.level_name,
            self.strings.get(BRING_QUESTION_KEY)
        );
        self.bring_question = Some(BringQuestion {
            question,
            item: item.to_owned(),
            who: who.to_owned(),
            answer: None,
        });
        true
    }

    /// Ответ, если дан; забрав его, окно убирается (следующая выдача спросит заново).
    fn bring_answer(&mut self) -> Option<bool> {
        let answer = self.bring_question.as_ref()?.answer?;
        self.bring_question = None;
        Some(answer)
    }

    /// ≙ `sub_5230E0`: ключ → собственная таблица строк уровня (`str_res.txt`), промах — пустая строка (как у оригинала). Читает репортёр наград для «Команда получила: …».
    fn str_res(&self, key: &str) -> String {
        self.strings.get(key).to_owned()
    }

    /// ≙ `sub_56E350(строка, 0)`: строка в ленту справа. Репортёр наград зовёт её в кадр завершения хук-акта квеста — синхронно с тиком, как dispose записи отчёта у оригинала (`0x624440` → `0x624080` → `0x56E350`): прямой вызов мира, не опрос.
    fn post_feed_line(&mut self, line: &str) {
        self.post_message(line);
    }

    /// ≙ `sub_5C71A0` — увольнение из отряда; правит СЛОВО ЖИВОЙ ЗАПИСИ.
    /// `[ДИЗ 0x5C71A0..0x5C71CA]` вся функция — два десятка байт, обе половины перенесены буквально:
    /// ```text
    /// 0x5c71ad  call 0x516670          ; младший байт слова записи
    /// 0x5c71b2  cmp  eax, 4            ; ...ровно 4 -- иначе выйти, ничего не делая
    /// 0x5c71b5  jne  0x5c71cf
    /// 0x5c71bb  call [eax + 0x14]      ; слот 5 сущности
    /// 0x5c71bf  mov  [ebp + 0xc], 8    ; ВТОРОЙ АРГУМЕНТ = 8
    /// 0x5c71ca  jmp  0x5287f0          ; хвостовой переход в смену стороны
    /// ```
    /// `sub_5287F0` кончается перезаписью младшего байта живой записи — `[ДИЗ 0x528A3E call 0x516670]` (старый байт), `[ДИЗ 0x528A46 call 0x515A30]` (`and [ecx+8], ~байт`), `[ДИЗ 0x528A50 call 0x518F80]` (`or [ecx+8], байт`).
    /// Второй писатель того же перехода — `sub_589E10` («уволить героя»): `[ДИЗ 0x589F93: push 8; 0x589F96: call 0x5287F0]`.
    /// ⇒ увольнение = `4 → 8` ([`registry::TEAM_CIVILIAN`]), раздаёт его та же дверь, что приём ([`Self::recruit_into_player_squad`]): иначе обход `walk(вид, 0x04, где)` выдавал бы уволенного за бойца, а снос на заходе
    /// `sub_50B960(0x700, 0xFFFFFFFB, 0x3B0000)` возил бы его за игроком. Пока обходы порта идут широкой маской `0xFF`, узкие вносят `R5`–`R9`.
    /// ОТСТУПЛЕНИЕ: оригинал отцепляет сущность от player-ОБЪЕКТА, у порта строка команды: уход — обратное [`Self::squad_add`], команда опустошается ([`turn::side_of_team`] отвечает `None` — тело не ходит, пустая `subteam` — ничей враг, [`PopulationPlacement::subteam`]).
    /// На какой стороне оригинал оставляет тело — не установлено, выбирать было бы запретом 2; соответствие бита `0x08` строке `alignment.txt` тоже не закрыто (сам бит увольнения доказан — разные вопросы).
    ///
    /// # ⛔ `R5.3`: ворот `if_can_dismiss` на ЭТОМ пути нет, заводить их было бы выдумкой
    ///
    /// * `[ПСК 0x589E10]` `if_can_dismiss` — не признак, а КЛЮЧ СТРОКИ: `sub_5230E0(врем, "if_can_dismiss")` (как `sub_5C64B0` достаёт `gqs_can_not_add_hero`), затем `sub_492000(врем, шаблон, имя героя)` и `sub_550A90(врем)` — окно «да/нет».
    ///   `[ДАН]` `Scripts/Logic/str_res.txt:111`: «Вы действительно хотите уволить %s?». Это ВОПРОС ИГРОКУ в экране героя, а не отбор;
    /// * байт `+108` читает не `sub_589E10`, а `sub_589B10`, и ПОСЛЕ увольнения: `[ПСК 0x589B10]` `sub_46D2B0(экран, 0, гейт && *(описание+108) != 0)` — включение КНОПКИ экрана;
    /// * этот метод — порт `sub_5C71A0`, скриптовой дороги; её единственный вызывающий `[ПСК 0x5D11E0]` (`PoL::HeroAct`) делает `sub_5C6A50(имя)` → `sub_5C71A0(сущность)` без `+108` и вопроса: `sub_5C71A0` целиком — `cmp eax, 4` и хвостовой `jmp 0x5287F0`.
    /// ⇒ с `cannot_dismiss` здесь скриптовый `remove_hero(player)` отказывал бы там, где оригинал исполняет. Байт `+108` читается там же, где у оригинала, — в подсчёте мест ([`Self::join_refusal`]); второй читатель — вместе с экраном героя.
    /// Половина ростера `remove_hero` — в акте ([`crate::logic::pol::act_entity`]): он уменьшает тот же счётчик, что поднял `add_hero` (`[ДИЗ]` `0x5D1234 cmp byte ptr [esi + 9], al` → `0x5D1242 call 0x5CA730`). Этот метод — только половина сущности, `sub_5C71A0`.
    fn squad_remove(&mut self, sys_id: &str) -> bool {
        let Some(index) = self.body_by_sys_name(sys_id) else {
            return false;
        };
        let Some(placement) = self.try_body_mut(index) else {
            return false;
        };
        if placement.team != squad::PLAYER_TEAM {
            return false;
        }
        placement.team = String::new();
        placement.subteam = String::new();
        // `R4a2b`: и слово записи, `[ДИЗ 0x5C71BF: mov [ebp+0xc], 8]` → `sub_5287F0(тело, 8)`.
        self.entities.set_team(index, registry::TEAM_CIVILIAN);
        self.squad.members.retain(|member| member.person != sys_id);
        if self.selected == Some(index) {
            self.selected = None;
        }
        // Реплики об уходе — зеркало пополнения и тоже ПОСЛЕ смены команды: уходящий из команды 4 уже вышел, обход `broadcast_teammate_voices` его не найдёт, а `dismiss` он получает первым аргументом (`recon-recruit-phrases.md` §4, п. 3).
        self.broadcast_teammate_voices(
            index,
            EntityEvent::TEAMMATE_DISMISS,
            EntityEvent::TEAMMATE_LEAVE,
        );
        // Зеркало `aiu_join` — [ДАН] `aiu_leave` «`%s` покинул(а) команду».
        let shown = self
            .try_body(index)
            .map(|placement| placement.display_name.clone())
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| sys_id.to_owned());
        let line = str_res::format1(self.strings.get("aiu_leave"), &shown);
        self.post_message(line);
        eprintln!(
            "kdr level {}: remove_hero({sys_id}) -- left, squad is now {}",
            self.level_name,
            self.squad.len()
        );
        true
    }

    /// Вторая половина `enable_level`/`disable_level`: ≙ `sub_534040(dword_70FC4C, …)` в `sub_549CF0`, перезаписывает битовую маску активных зон выхода ТЕКУЩЕЙ карты.
    /// ОТСТУПЛЕНИЕ: маски у порта нет — оригинал кэширует слово на объекте мира (читает слот 9, `sub_5498A0`), порт каждый раз ВЫВОДИТ её из `.grid`, на котором стоит отряд ([`Self::party_joint_masks`]): инвалидировать нечего, следующий вопрос видит новый ответ.
    /// Метод пересчитывает и СООБЩАЕТ: строка в терминале — способ владельцу увидеть закрытый шлюз `_monorail.act`. Пересчёт через [`Self::open_exit_slots`], как у [`Self::party_exit`]: расхождение «объявлено» и «где можно пройти» невозможно.
    fn refresh_exit_mask(&mut self) {
        let open = self.open_exit_slots();
        eprintln!(
            "kdr level {}: exit zones now open: {open:?}",
            self.level_name
        );
    }

    /// ≙ `sub_523B10` — отдать назначение менеджеру экранов и вернуться; уровень НЕ грузит, и этот тоже.
    /// Контракт §6: имя паркуется в [`GameScene::pending_level_change`], смена — в конце [`GpuScene::tick`]. ⛔ Здесь нельзя: вызов внутри [`GameScene::pump_campaign`], тика очереди актов, а сцена не заменит себя, пока очередь на ней идёт.
    fn request_level(&mut self, destination: &str) {
        eprintln!(
            "kdr level {}: level({destination}) -- level change requested",
            self.level_name
        );
        self.pending_level_change = Some(destination.to_owned());
    }

    /// ≙ `sub_46AF10` → `sub_46BCE0` — имя ролика без пути и расширения отдаётся плеер-листу; плеер КРУТИТСЯ ЗДЕСЬ (вложенный цикл оригинала), и лишь потом вызывающий продолжает.
    /// Вложенного цикла у порта нет: плеер ПОДНИМАЕТСЯ оверлеем-полем ([`Self::movie`]) на этой же сцене, акт ([`crate::logic::pol::world::ScriptWorld::movie_playing`]) и весь этот тик ждут конца. Пока он поднят:
    /// * плёнка — настоящая [`FilmScene`] (тот же `Openh264Source` + `.ogg`, что у загрузочных плёнок); `[ДАН]` все восемь поставочных `.bik` несут перекодировки `.h264`/`.fps`/`.ogg`;
    /// * тема уровня срезана на время (`stop_theme` ≙ KDR-126 + [`MusicDirector::film_cut_theme`]) и возвращается по концу ([`Self::resume_level_theme`]);
    /// * пометка просмотренности ставится ДО открытия файла ≙ верхний цикл `sub_46BCE0` ([`crate::logic::movies::mark_watched`]): сюжетный ролик попадает в видеотеку так же, как библиотечный;
    /// * ролик, который порт открыть не может, — ВИДИМАЯ ошибка (`Self::gpu_error` → диагностический экран), не «успешное прохождение».
    /// ⛔ Поднятие не может сменить сцену (контракт §6: идёт внутри тика очереди актов) и не должно пересобирать уровень: плёнка его замораживает, за оверлеем ничего не продвигается.
    fn play_movie(&mut self, name: &str) {
        // ≙ верхний цикл `sub_46BCE0`: пометка просмотренности — до открытия файла, из КОПИИ имени с расширением, как в таблице роликов (`episode2.bik`).
        crate::logic::movies::mark_watched([format!("{name}.bik")]);
        let Some(source) = video::Openh264Source::open(&self.assets.film(name)) else {
            // Ошибка декодирования/отсутствия файла — ВИДИМАЯ: диагностический экран следующего кадра, а не «плёнка кончилась, играем дальше».
            let message = format!(
                "kdr level {}: movie({name}): нет перекодированного ролика Video/{name}.h264",
                self.level_name
            );
            eprintln!("{message}");
            self.gpu_error = Some(format!("movie {name}: no transcoded .h264 beside the .bik"));
            return;
        };
        // Тема уровня глохнет на время плёнки (`stop_theme`) + знание плеера о перерыве, чтобы после фильма она вернулась.
        muffle::Sound::with(|sound| sound.stop_theme());
        self.music.film_cut_theme();
        let audio = self.assets.film_audio(name);
        self.movie = Some(FilmScene::overlay(vec![FilmClip::playing(
            Box::new(source),
            Some(audio),
        )]));
        eprintln!(
            "kdr level {}: movie({name}) -- the film is up; the act queue holds",
            self.level_name
        );
    }

    /// Вопрос акта «плёнка ещё идёт?» — порт вложенного цикла `sub_46BCE0`. [`Self::movie`] снимает сам тик кадра, когда плёнка доиграла или пропущена (Space/Esc; мышь цикл оригинала не читает; политика TD-V01 внутри [`FilmScene`]).
    fn movie_playing(&self) -> bool {
        self.movie.is_some()
    }

    /// ≙ `WinGameAct` / `LooseGameAct`: поднять флаг «игра кончена» (`*(sub_5C3960() + 18) = 1`) и уйти на экран победы (`off_6F28AC`) либо поднять модальное окно поражения над главным экраном (`off_6F20F4`/`off_6F27E4`).
    /// Флаг — [`Self::game_ended`]; с этого кадра [`GpuScene::tick`] живёт веткой флага `sub_46B900` (`[ДИЗ 0x46bb21]`): ни кадра уровня, ни логики хода — только рендер и тик скриптовой очереди.
    /// * победа (`wingame`, такт 2 `0x630BA0`): `[ПСК]` `sub_47B240(sub_403D20(), off_6F28AC)` — снос уровня уходом на экран победы; `off_6F28AC` = форма `CreditsMenu` (`recon-menu-graph`).
    ///   Смена отложена в [`Self::pending_shell_menu`] и исполняется в хвосте [`GpuScene::tick`] (контракт §6: нас зовёт тик очереди актов, сцена не заменит себя изнутри);
    /// * поражение (`loosegame`, `0x6332F0`): `[ПСК]` спрятать виджет главного экрана (`off_6F20F4`/`off_6F27E4` — HUD) и поднять модальное окно опций в РЕЖИМЕ 2 (`Screens::show(7)` + `setMode(2)`) — «загрузись или уходи»: [`Self::open_end_of_game_dialog`].
    /// ОТСТУПЛЕНИЕ: панель `SaveLoad` у окна не рисуется, «ok» значит «уход в главное меню», а не «загрузить сейв» (сейвовой системы в порту нет).
    fn end_game(&mut self, win: bool) {
        self.game_ended = Some(win);
        // Телеметрия headless-прогона: конец игры — событие наравне со смертью и ходами.
        self.note_trace("game_over", None, None, format!("win={win}"));
        eprintln!(
            "kdr level {}: {} -- the game is over ({})",
            self.level_name,
            if win { "wingame" } else { "loosegame" },
            if win {
                "credits next; deferred switch"
            } else {
                "mode-2 dialog up, level frozen"
            }
        );
        if win {
            self.pending_shell_menu = Some("CreditsMenu");
        } else {
            self.open_end_of_game_dialog();
        }
    }

    // Шесть глаголов ходьбы.

    /// ≙ `PoL::MovePersonAct::start` (`0x633810`) шаг в шаг. Порядок отказов — оригинала: имя, не разрешившееся ни в кого, проверяется раньше координат, координаты раньше пути.
    /// 1. `sub_5C6A50(sys_id)` — обход сущностей уровня по `entity->info->sysId`. ⚠️ `sys_id`, не отображаемое имя; аналог порта — [`PopulationPlacement::sys_name`] (по нему же `disappear`/`spawnz`).
    /// 2. [`MoveTarget::Zone`] разрешает `sub_633720` ([`crate::logic::grid::Grid::named_cell`]); имя, которого нет ни в одной клетке, — отказ.
    /// 3. `0 <= x < width && 0 <= y < height` по размеру сетки.
    /// 4. тело уже на целевой клетке — отказ (`sub_6336F0`).
    /// 5. `sub_55C2E0(entity, x, y, &path)` строит маршрут; пустой маршрут — отказ, ТИХО и без ошибки ([`crate::logic::path::PassField::path_to`]).
    /// 6. три параметра движения перезаписываются строкой `3 * gait`, старые сохраняются ([`MoveGait::parameters`], байты — в доке).
    /// 7. `sub_5AD870(entity, path, 0x80020)` строит активность — [`Self::start_move_along`] с [`activity::MASK_MOVE_SCRIPT`].
    /// Ходьбы ПЕР-ТЕЛЬНЫЕ (как муверы оригинала на сущностях): `|`-группа, ходящая два тела разом ([ДАН] `_helen.act:23`, до шести `runz`), идёт ПАРАЛЛЕЛЬНО. Новый заказ телу с живой ходьбой заменяет её (слот 7 `sub_448EA0`); заказы разным телам не взаимодействуют.
    fn script_move(
        &mut self,
        sys_id: &str,
        target: crate::logic::pol::world::MoveTarget<'_>,
        gait: crate::logic::pol::world::MoveGait,
    ) -> Option<crate::logic::pol::world::ScriptMove> {
        use crate::logic::pol::world::MoveTarget;

        // Шаг 1. `sub_5C6A50` обходит ВЕСЬ список сущностей и берёт первое совпадение; выбывшее тело в списке уже нет ([`Self::is_gone`]).
        let Some(body) = self
            .bodies()
            .find(|(_, placement)| placement.sys_name == sys_id)
            .map(|(number, _)| number)
            .filter(|&number| !self.is_gone(number))
        else {
            eprintln!(
                "kdr level {}: script move: no entity with sys_id {sys_id:?}",
                self.level_name
            );
            return None;
        };
        let grid = self.grid.as_ref()?;
        // Шаг 2. Форма зоны: `sub_633720` отвечает ПЕРВОЙ клеткой с этим именем в собственном порядке хранения оригинала (`Grid::named_cell`: не порядок файла).
        let (x, y) = match target {
            MoveTarget::Cell { x, y } => (x, y),
            MoveTarget::Zone(name) => match grid.named_cell(name) {
                Some((x, y)) => (
                    i32::try_from(x).unwrap_or(i32::MAX),
                    i32::try_from(y).unwrap_or(i32::MAX),
                ),
                None => {
                    eprintln!(
                        "kdr level {}: script move: no cell on this map is labelled {name:?}",
                        self.level_name
                    );
                    return None;
                }
            },
        };
        // Шаг 3. Границы — по `dword_70FC4C+4`/`+8`.
        let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else {
            eprintln!(
                "kdr level {}: script move: ({x},{y}) is off the map",
                self.level_name
            );
            return None;
        };
        let Some(target_hex) = grid.index(x, y) else {
            eprintln!(
                "kdr level {}: script move: ({x},{y}) is off a {}x{} map",
                self.level_name, grid.width, grid.height
            );
            return None;
        };
        // Шаг 4. Уже там.
        let start_hex = self.body(body).hex;
        if start_hex == target_hex {
            eprintln!(
                "kdr level {}: script move: {sys_id} already stands on ({x},{y})",
                self.level_name
            );
            return None;
        }
        // Шаг 5. Маршрут. Перед `sub_55C2E0` идёт `sub_55C270(entity, 0, 0, 3)` — свежая волна, что и есть пересчёт поля здесь.
        // Занятость walker-ная: скриптовая езда техники (и пеший скрипт) строится той же волной, что приказ игрока (полоса корпуса — [`Self::cut_path_at_swept_blockade`], враги не занимают клетки ТЕХНИКЕ игрока), [`Self::walker_occupancy`].
        let sealed = self.sealed_grid.as_ref()?;
        let occupancy = self.walker_occupancy(body, self.body(body));
        let field = PassField::compute(sealed, start_hex, occupant_lookup(&occupancy));
        let sealed = self.sealed_grid.as_ref()?;
        let path = field.path_to(sealed, target_hex).unwrap_or_default();
        if path.is_empty() {
            eprintln!(
                "kdr level {}: script move: hex {target_hex} is unreachable from {start_hex} for \
                 {sys_id} -- the act finishes, silently, as the original's does",
                self.level_name
            );
            return None;
        }
        // «Доехал и встал»: полоса корпуса — тот же постфильтр, что у приказа игрока.
        let path = self.cut_path_at_swept_blockade(body, path);
        // Шаг 6. Строка походки и то, что она вытеснила.
        let saved = self.script_apply_gait(body, gait)?;
        // Шаг 7. Активность. При (диагностируемых) отказах `start_move_along` — нет снимка движения, нет замеряемой скорости клипа — параметры возвращаются сразу, чтобы не ходившее тело не осталось сидеть до конца уровня.
        if !self.start_move_along(body, &path, activity::MASK_MOVE_SCRIPT) {
            self.script_restore_gait(saved);
            return None;
        }
        Some(saved)
    }

    /// ≙ `activity->isRunning()` в `PoL::MovePersonAct::update` (`0x633AB0`). Пер-тельный слот [`Self::active_movements`] стоит за актом `+64`: «идёт» = «у ЭТОГО тела есть живая ходьба».
    /// Замена ходьбы более новым заказом видна акту как «идёт» (акт ждёт НОВУЮ ходьбу; у оригинала старый акт по собственной цепочке `+64` увидел бы «не идёт»; на поставочных данных перекрывающих заказов одному телу нет).
    fn script_move_running(&self, body: usize) -> bool {
        // Ходьба ПЕР-ТЕЛЬНАЯ: «идёт» = «у тела есть живой слот»; заказы разных тел идут параллельно, как у оригинала.
        self.active_movements
            .iter()
            .any(|active| active.index == body)
    }

    /// ≙ половина восстановления `PoL::MovePersonAct::update` (`0x633AB0`): `sub_545F70`/`sub_545FC0`/`sub_5460C0` со своими сохранёнными `+52/+56/+60`, затем активность освобождается.
    fn script_move_finish(&mut self, handle: crate::logic::pol::world::ScriptMove) {
        self.script_restore_gait(handle);
        eprintln!(
            "kdr level {}: script move of body #{} finished on hex {}",
            self.level_name,
            handle.body,
            self.try_body(handle.body)
                .map_or(usize::MAX, |placement| placement.hex)
        );
    }

    /// ≙ `sub_630F10`: настоящий выстрел `shooter → target` — тот же полный путь, что у игрока и ИИ ([`Self::fire_between`], слот 7): камера выстрела, трассер, время полёта, урон, расход патронов.
    fn script_shoot(&mut self, shooter: &str, target: &str) -> bool {
        let (Some(from), Some(to)) = (
            self.body_by_sys_name(shooter),
            self.body_by_sys_name(target),
        ) else {
            eprintln!("kdr pol: shoot {shooter} -> {target}: нет такой пары тел");
            return false;
        };
        self.fire_between(from, to)
    }

    /// ≙ `sub_631170`: активность выстрела ещё жива. Стрельба у сцены одна ([`Self::active_shot`]) — её наличие и есть «ещё идёт».
    fn script_shot_running(&self, _shooter: &str) -> bool {
        self.active_shot.is_some()
    }

    /// kill-режим ≙ `sub_518BC0(цель, виновник)` из `sub_631170`: безусловная гибель с полным здоровьем. [`Self::debug_kill_body`] стоит на этом пути (`retire_dead_body` называет его скриптовой дверью `sub_631170`):
    /// оповещение `3` с виновником, реплика смерти, стратегия гибели, снятие записи.
    fn script_kill_by(&mut self, target: &str, perpetrator: Option<&str>) {
        // Акт держит `runtime::with`, а гибель оповещает кампанию тем же `with`: заявка кладётся в очередь и исполняется кадром ниже.
        self.script_kill_queue
            .push((target.to_owned(), perpetrator.map(str::to_owned)));
    }

    /// ≙ `sub_5C6A50(name)` → `sub_5164E0` → `sub_546990(e)` — где тело с этим `sys_id` СЕЙЧАС.
    /// «Сейчас», а не «где говорит размещение»: идущее тело живёт в [`ActiveMovement::body`], а [`PopulationPlacement::position`] пишется обратно лишь по концу ходьбы ([`Self::advance_active_movement`]);
    /// у оригинала сущность и есть ходок, иначе `camfollow` встал бы на гекс отправления (дефект, который предупреждает [`Self::advance_camera_take`]).
    /// ⚠️ ТРУП — не ответ, и это `[ВЫВ]` из структуры оригинала, не замер: выдаёт ли итератор `sub_5C6A50` (`sub_5205F0(reg, it, 0x700, 0xFF, …)`) мёртвую сущность, разведкой не установлено; выдавать не может —
    /// эмиттер смерти `sub_5D0020` кладёт позицию жертвы в карту, которую читает ВТОРОЙ шаг `camfocus`, а он идёт только при промахе ПЕРВОГО: реестр, хранящий мёртвых, сделал бы запись оригинала недостижимой (вывод, не факт).
    /// Тест `debug_kill_body` — причина проверки [`PopulationPlacement::corpse`] вместе с [`Self::is_gone`]: шов смерти кладёт труп, не опустошая пул HP, а `is_gone` — вопрос про HP.
    /// `R4c`: у погибшего человека сюда доходить нечему — смерть снимает запись, обход его не выдаёт. Проверка по `corpse` жива для сущности, чья стратегия гибели отказалась отдавать слот ([`crate::logic::death::DeathStrategy::FeralCar`]): `sub_5C6A50` выдал бы её.
    fn entity_position(&self, sys_id: &str) -> Option<[f32; 3]> {
        let index = self
            .bodies()
            .find(|(_, placement)| {
                placement.sys_name == sys_id && !placement.is_gone() && placement.corpse.is_none()
            })
            .map(|(number, _)| number)?;
        if let Some(active) = self.active_movements.iter().find(|a| a.index == index) {
            return Some(active.body.position().to_array());
        }
        self.try_body(index).map(|placement| placement.position)
    }

    /// ≙ `sub_4315D0(objects, name)` → `+372/+376/+380` записи.
    /// `[ВЫВ]` три подряд float читаются как мировая ПОЗИЦИЯ объекта (`recon-script-04-acts` §Q9); у порта — трансляция матрицы размещения ([`crate::logic::objects::LevelObject::world`], векторы-строки, элементы 12/13/14, те же три читают эффекты `GameScene`).
    /// ⚠️ ПЕРВОЕ размещение имени побеждает: имена повторяются (`h_house` ставит две разные двери `edoor`, [`objects::LevelObjects::by_name`]); `sub_4315D0` — поиск с единственным ответом по тому же списку.
    fn object_position(&self, name: &str) -> Option<[f32; 3]> {
        let object = self.level_objects.by_name(name).next()?;
        let position = [object.world.0[12], object.world.0[13], object.world.0[14]];
        position
            .iter()
            .all(|value| value.is_finite())
            .then_some(position)
    }

    /// ≙ `sub_494300(cameraman, point, seconds)` — `Cameraman::MoveTo` через [`Self::center_camera_on_over`], то есть через тот же поиск [`crate::logic::camera_focus::choose_focus_direction`] (`sub_4939E0`), что и любой другой фокус порта.
    /// ⚠️ Только целится, сознательно: `sub_494300` — лист, чистит ключевой трек оператора и кладёт новый; не трогает activity take `CameramanImp`, не запирает игрока, ничего не объявляет. Скриптовый полёт — обычный [`Camera::fly_to`], первое действие игрока мышью/клавиатурой отменяет его ([`Camera::cancel_flight`]).
    /// ⛔ Кто побеждает, когда скрипт и игрок хотят камеру одновременно, НЕ решено: приостановка [`Self::camera_take`] «потому что скрипт заговорил» была никем не замеренным архитектурным решением и молча ломала слежение; что оригинал делает с мышью во время скриптового хода, нигде не дизассемблировано,
    /// а катсцена запирает ввод другим механизмом (`ScriptSceneScreen`, D3). Открытый вопрос координатору (запрет 2), не ответ.
    fn camera_move_to(&mut self, point: [f32; 3], seconds: f32) {
        self.center_camera_on_over(point, seconds);
    }

    /// ≙ `sub_6341B0` (`0x6341B0`): сцена ждёт ухода виджета `"LoadingScreen"`. Чтение функции целиком (и почему уровень порта отвечает «открыто») — [`crate::logic::script_scene::ScriptSceneMode::gate_open`].
    fn scene_gate_open(&self) -> bool {
        crate::logic::script_scene::ScriptSceneMode::gate_open(self.screens)
    }

    /// ≙ `SceneLock::SceneLock` (`sub_634B80`): запущена ещё одна `sscene`. `game.anispeed`, которого просит режим, возвращается наружу и ставится через [`Self::set_anispeed`]: живая смена перемасштабирует ЗАМЕРЕННЫЕ скорости корневого движения, это может сцена.
    fn enter_scene_mode(&mut self) {
        let (width, height) = self.scene_mode_size;
        let anispeed = self.anispeed;
        let stage = crate::logic::script_scene::SceneStage {
            hud: self.hud.as_mut().map(|hud| &mut hud.screen),
            screens: &mut self.screens,
            width,
            height,
        };
        if let Some(forced) = self.scene_mode.acquire(stage, anispeed) {
            eprintln!(
                "kdr level {}: sscene -- cutscene mode on, anispeed {anispeed} -> {forced}",
                self.level_name
            );
            self.set_anispeed(forced);
        }
    }

    /// ≙ `SceneLock::~SceneLock` (`sub_634BB0`).
    fn leave_scene_mode(&mut self) {
        let (width, height) = self.scene_mode_size;
        let stage = crate::logic::script_scene::SceneStage {
            hud: self.hud.as_mut().map(|hud| &mut hud.screen),
            screens: &mut self.screens,
            width,
            height,
        };
        if let Some(restored) = self.scene_mode.release(stage) {
            eprintln!(
                "kdr level {}: sscene -- cutscene mode off, anispeed back to {restored}",
                self.level_name
            );
            self.set_anispeed(restored);
        }
    }

    /// Вся первая половина `sub_62FCD0`/`sub_550FB0` — в [`GameScene::show_say_window`], здесь шов.
    fn say_show(&mut self, who: &str, phrase_key: &str) -> bool {
        self.show_say_window(who, phrase_key, crate::logic::say::SayOwner::Act)
    }

    /// ≙ жетон `DialogScreen+92`: пока `true`, вся очередь скриптовых актов стоит.
    fn say_window_open(&self) -> bool {
        self.say_window.as_ref().is_some_and(|window| window.open)
    }

    /// ≙ уборка после возврата из вложенного цикла.
    fn say_finish(&mut self) {
        self.finish_say_window();
    }
}
