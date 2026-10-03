//! Мост скриптового мира: `impl ScriptWorld for GameScene` и вспомогательные входы.

use crate::level::scene::*;

// C4: the ONE real implementation of the script's view of the world

/// **Task C4.** Until this existed the game handed the campaign
/// [`NoWorld`](crate::logic::pol::world::NoWorld) and all sixteen verbs went nowhere: session C's
/// three other tasks were written, proved by tests and called by nothing — defect №1 of
/// `docs/REGLAMENT.md` §6, for the sixth time in this project.
///
/// ≙ the globals through which the original's acts reach the level: the entity registry
/// (`sub_5C6A50`), the spawner (`dword_70FD74`), the faction manager (`sub_576080`), the roster
/// (`sub_5CA090`) and the screen manager (`dword_70D3F4`). The port has no globals for those, it has
/// a `GameScene` — so the scene IS the world, and [`GameScene::pump_campaign`] hands `self` down.
///
/// Contract: `docs/superpowers/specs/2026-08-19-script-engine-session-c-seam.md`.
impl crate::logic::pol::world::ScriptWorld for GameScene {
    /// ≙ spawner slot 12 `sub_54B490` — see [`GameScene::script_spawn`].
    fn spawn_by_sys_id(&mut self, sys_id: &str) -> usize {
        self.script_spawn(sys_id)
    }

    /// ≙ `PoL::DisappearAct` `0x633460`: `while (e = sub_5C6A50(X)) sub_5C6960(e);` — a LOOP, so
    /// EVERY body carrying this `sys_id` goes, not just the first. On `h_house`
    /// `disappear(controller)` takes both the light and the medium one.
    ///
    /// **This is not a death** (`recon-script-09` §5): no death event, no corpse, no entry in any
    /// killed list.
    ///
    /// **`R4a2`: исчезнувшее тело исчезает ПО-НАСТОЯЩЕМУ.** `[ПСК 0x51F590]` удаление из реестра
    /// у движка обнуляет слот и тут же зовёт удаляющий деструктор
    /// (`[ДИЗ 0x51F5C2: mov dword [eax+edx*4],0]`, `[ДИЗ 0x51F5CD: call [eax]]`) — отдельного
    /// «отцепить, но оставить жить» там нет вовсе (`docs/audit/2026-08-22-registry-01-structure.md`
    /// §5). Значит после этого глагола слот свободен, тела нет, и обращение по его прежнему номеру
    /// отвечает «нет такого».
    ///
    /// Пометки для этого пути больше не существует: до `R4a2` тело лежало во втором хранилище и
    /// его приходилось помечать `vanished`, потому что удалить его оттуда было нечем. Хранилище
    /// одно — помечать нечего.
    ///
    /// ⚠️ Смерть этим НЕ трогается: там тело только помечается, и разбирают её `R4b`/`R4c`.
    ///
    /// A name nobody carries removes nothing and is not an error — the original's loop simply never
    /// starts.
    fn disappear(&mut self, sys_id: &str) -> usize {
        let bodies: Vec<usize> = self
            .bodies()
            .filter(|(_, placement)| placement.sys_name == sys_id && !placement.is_gone())
            .map(|(number, _)| number)
            .collect();
        // Наглядная часть снимается ПЕРВОЙ, и это порядок оригинала: `[ДИЗ 0x5C69DF..0x5C69F3]`
        // `sub_5C6960` зовёт `sub_5164E0` (→ `sub_546430`, снять узел со сцены) вплотную перед
        // `sub_51F590`. ⚠️ У СМЕРТИ этой пары нет — там узел остаётся и становится трупом
        // (`undraw_bodies`, его собственная оговорка). У порта порядок ещё и обязателен: рисуемый
        // индекс лежит внутри записи, и после `erase` спрашивать его было бы не у кого.
        self.undraw_bodies(&bodies);
        // R3: из ОБЩЕГО СПИСКА тело уходит по-настоящему. `PoL::DisappearAct` (`0x633460`)
        // зовёт `sub_5C6960` на каждое найденное тело, а тот — `sub_51F590`, то есть удаление из
        // реестра: слот обнуляется, соседи не сдвигаются, номера остальных тел не меняются.
        //
        // Обход и удаление идут ОДНИМ проходом, тем же механизмом, что и групповой снос движка
        // (`sub_50B960`): шаг делается ПОСЛЕ того, как текущий слот обнулён. Реестр между шагами
        // никем не занят — это и есть то свойство, ради которого курсор сделан значением, и
        // второго прохода со списком приговорённых оно не требует.
        // (глазные прогоны 09.09): у ИСЧЕЗАЮЩЕГО носителя экипаж не выбрасывается
        // немедленно. Трамвай china_town «ездит» телепортом `_bus_turn.act`
        // (`disappear`+`spawnz` одним триггером), и живой прогон дважды показал, что владелец
        // ждёт от «уехал» ЕЗДУ, а не высадку на месте посадки. Оригинал бросает экипаж «в
        // никуда» (поле носителя висит на удалённой сущности, фигуры скрыты навсегда — разведка
        // `docs/audit/2026-09-09-kdr144-crew-of-vanishing-carrier.md` §1); порт держит пассажиров
        // «в пути» ([`RespawnCrew`]): первый же `spawnz` техники в этом же прогоне скриптовой
        // очереди забирает их в новый корпус (фигуры остаются запаркованными — боец едет), а
        // если корпуса не будет, [`GameScene::pump_campaign`] выбросит остаток видимо на клетки
        // вокруг СТАРОГО места — путь гибели носителя (`sub_5824F0` → `[ДИЗ 0x582666]`).
        // Расхождение с оригиналом записано в KNOWN_DIVERGENCES.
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
                // Только поле+бит места: фигуры уже запаркованы посадкой, клетку никто не
                // занимает, стратегия экипажа уходит вместе с записью носителя.
                self.seat_passenger(passenger, None);
            }
            eprintln!(
                "kdr level {}: disappear #{number} carries {} passenger(s) -- waiting for the \
                 respawned hull (sub_5824F0's drop is the fallback, not the first move)",
                self.level_name,
                passengers.len()
            );
            // Дедлайн фолбэка: 2 с игрового времени — с запасом поверх любых межкадровых
            // разрывов листьев одного акта (обычно 1–2 кадра по 16–50 мс).
            self.respawn_crew.push(RespawnCrew {
                hex,
                rings,
                passengers,
                due_tick: self.trace_tick.saturating_add(120),
            });
        }
        // `N2`: уходящие пассажиры слезают с носителей ДО удаления — [`Self::leave_any_carrier`].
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

    /// ≙ `PoL::DestructAct` `0x630D10`: `ExpMan` слот 6 `(имя, 10000.0f)` — дескриптор с
    /// `radius = 0` ([`crate::logic::pol::act_entity::DESTRUCT_DAMAGE`], константа
    /// декоративна: нулевой радиус снимает с цели сравнение с прочностью, см.
    /// [`objects::LevelObjects::smash_unconditionally`] про сверку с кэшем
    /// `sub_430BD0`) ⇒ разрушить объект по имени.
    ///
    /// Обычный путь — [`Self::destroy_object`] с тем же фильтром фазы 2,
    /// что у взрыва (первая destructible-запись имени, не разрушенная ранее). Возврат
    /// (центр AABB) игнорируется: у акта нет потребителя точки.
    ///
    /// Сцена спасения Томаса: если обычный путь отказал ПО ПРОЧНОСТИ — запись цели
    /// без `hitpoints`/`crushtype` (`depot01a` на freezone: решётчатая дверь
    /// `usekey=picklock`, единственный способ выпустить Томаса, `__sys.act:131`) —
    /// script-причина всё равно разрушает: скрыть дроу записи, освободить её гексы,
    /// взвести `+400`. Шаги (2)–(3) повторяют хвост [`Self::destroy_object`] (туда лезть
    /// нельзя — зона параллельной правки выстрела), эффекты/звук не нужны: у таких
    /// записей материал не задан, и ветки эффектов у `destroy_object` всё равно
    /// молчат. `[ДАН]` глагол встречается 15 раз в пяти шипнутых `.act` (depot01a,
    /// robot01–12, fence_gates, barrier_things, delichi_lift_4); прежняя строка «0 раз»
    /// была ошибкой чтения корпуса (grep считал файл бинарным).
    fn destruct(&mut self, name: &str) {
        if let Some(centre) = self.destroy_object(name, "script", None) {
            eprintln!(
                "kdr level {}: destruct({name}) -- разрушен, центр {centre:?}",
                self.level_name
            );
            return;
        }
        // Обычный путь отказал. Различаем «уже разрушена» (одноразовость +400 —
        // повтор ничего не делает, как у оригинала) от «не прошла по прочности».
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
        // §A6(п.19): та же память карт, что у взрыва.
        crate::logic::destroyed_memory::record_destroyed(&self.level_name, name);
        let object = self
            .level_objects
            .get(placement)
            .expect("индекс из smash_unconditionally всегда валиден");
        let crush = object.crush_type;
        let at = [object.world.0[12], object.world.0[13], object.world.0[14]];
        // (2) Скрыть меш — тот же приём хвоста destroy_object: опустошить геометрию
        // дроу разрушенной записи в слепке и пересобрать уровень следующим кадром.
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
        // (3) Освободить гексы, если объект их держит в реестре проходимости — и, когда
        // реестр отвечает мимо (клетка решётки зовётся иначе, чем размещение), ПО СЛЕДУ
        // РАЗМЕЩЕНИЯ: AABB (или центр+кольцо без `box_size`) → гексы → [`doors::write_edges`]
        // с open=true. Кейс: `destruct(depot01a)` на freezone — клетка (4,26) несёт
        // `ManObjName:griddoor` (флаг 1, реестр), а размещение зовётся `depot01a`; lookup
        // по имени размещения пуст, `force_open` молчит — и путь Томаса (377 → 1477) стоял
        // запертым (run.log:2786). Файл вокруг решётки ПРОХОДЕН (рёбра (4,26) нулевые,
        // [ПСК] волной) — запечатка ставится реестром на загрузке, поэтому поднять её —
        // та же запись открытых рёбер `sub_437170`, что у ForceOpen.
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

    /// ≙ `PoL::DoorAct::start` `0x62FFA0`: find the level object, check it carries the door
    /// property, move it, and take the DURATION back from the door itself.
    ///
    /// Длительность теперь та же, что у оригинала — `возврат SetOpen − t`
    /// ([ДИЗ 0x62FFA0: `+24 = v9 - v8`]), где возврат = `max(длительность_детали × Δфазы)
    /// + t + 0.2` ([ДИЗ 0x426740..0x4267E8], константа [ДАН 0x6833C0]; длительность детали —
    /// из дорожек `.mllev`, [ДАН]). Скрипт зовёт СЛОТ 4 (`SetOpen`, `sub_426670`), а не
    /// Toggle: состояние ставится ЯВНО (`bool = фаза > 0.5`), поэтому дверь, уже стоящая в
    /// просимом состоянии, не инвертируется — она едет ноль фазы и хвостовые `0.2`
    /// (у оригинала `sub_426BD0` при `|target − phase| < 0.001` движение не заводит).
    /// Неизвестное имя — `0.0`: у оригинала `+24` остаётся нулём конструктора, и акт
    /// кончается на первом же `update`.
    ///
    /// Рёбра пишутся в ЗАПЕЧАТАННУЮ таблицу ([`Self::sealed_grid`],
    /// `SealedGrid::door_edges_mut`) — ту же, на которой `start_move_to_cursor` строит
    /// [`crate::logic::path::PassField`] и отвечает «hex N is unreachable». Прежний
    /// писок в сырую [`Self::grid`] (копия для `-entry N`) ничего не менял игроку:
    /// клик-путь ([`Self::apply_object_use`]) и взрыв ([`Self::blow_doors_open`]) пишут
    /// в запечатанную, скриптовый — нет, и «открытая» катсценой дверь оставалась стеной
    /// (`td.log` 2026-09-07: `open(bardoormain) -- moving` и следом пачки
    /// `hex N is unreachable`). `sub_4370A0` оригинала пишет в ЕДИНСТВЕННУЮ таблицу
    /// клеток уровня — у порта их две, и живая из них запечатанная. Успех поднимает
    /// [`Self::grid_overlay_dirty`] (перерисовать слой проходимости, как делает взрыв)
    /// и перерисовку слоя проходимости ([`Self::grid_overlay_dirty`]). Память кампании
    /// ([`crate::logic::door_memory`], мемо «уже употреблено») скриптовая дверь НЕ наполняет:
    /// дерево 1 `levels.dat` пишет только `sub_57A960`, чей единственный вызывающий —
    /// клик-употребление `sub_56FE80`; иначе катсценная дверь ожила бы уже ОТКРЫТОЙ при
    /// повторном входе, до положенного триггера (аудит 2026-09-10-behavior-parity
    /// §9 — дверь бара).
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
        // Телеметрия headless-прогона — скриптовая дверь поехала (или уже
        // стояла в просимом состоянии). Актёра у акта нет, `actor` пустой.
        self.note_trace(
            "door",
            None,
            None,
            format!("name={key} open={open} move_seconds={seconds:.3}"),
        );
        seconds
    }

    /// The divisor of `exp(N)` — see [`GameScene::experience_recipients`].
    fn squad_size(&self) -> usize {
        self.experience_recipients().len()
    }

    /// ≙ `sub_526A20`'s own handing-out loop plus `sub_514190`: one number per fighter, in squad
    /// order, added to the live pool and run through the level-up half of `sub_514190`
    /// ([`crate::logic::experience::Experience::give`]).
    ///
    /// The split itself is [`crate::logic::pol::act_world::split_experience`], which reproduces the
    /// original's arithmetic including its sign bug; nothing is re-decided here. A body with no
    /// experience pool at all (a vehicle, a trader) cannot be a recipient — the filter this walks
    /// keeps to [`Section::People`].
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
            // W1 ≙ [0x5141EA]: раздача за убийство (главный вход) — cue 25 на подъёме.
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

    /// ≙ `PoL::GiveItemsAct` `0x6331D0` → `sub_5C6E70`: resolve the name and apply the found
    /// record to the target's things (`sub_53C890`).
    ///
    /// **[ДИЗ 0x5C6E70] the name has exactly ONE reader — `Scripts/Logic/item_sets.txt`.**
    /// The act calls `sub_537C60(name, out, &index)`, whose table filename is the pointer
    /// `off_7040DC` = `"scripts/logic/item_sets.txt"` (data read at that address in kdgame.exe);
    /// it walks the rows comparing the FIRST column exactly (`char_traits<char>::compare`) and
    /// copies the SECOND column out. The only other filename in the function is an SEH catch
    /// funclet (0x537E09, `push off_7040E0` = `"scripts/spawn/item_sets.txt"`, resume 0x537CF1)
    /// — a fallback to a file the shipped data does not carry, so on live data the reader is
    /// Logic/item_sets.txt alone. None of the five item tables (weapons/ammunition/armors/
    /// equipment/grenades) is opened anywhere in this tract — `give(standart_medikit)` works
    /// because THAT NAME IS ALSO A SET (`item_sets.txt:121` → `medikit (standart_medikit)`).
    /// A miss logs `parseThingScript: нет набора предметов <name> в item_set.xls` (string
    /// `unk_698334`) and the act ends — the original gives nothing and raises nothing. A set
    /// whose CONTENT does not parse logs `ошибочный набор предметов` + the row number + the
    /// position (`unk_698360`, `unk_698390`, `unk_6983A8`) and also ends quietly; the port keeps
    /// both message classes (`ItemSets` keeps unparseable rows as diagnostics, [`ItemSets::get`]
    /// misses them).
    ///
    /// The found content is the thing script (`sub_53C890`: tolower the whole line, then one
    /// factory call per item — the `UsualThingFactory` slots the ThingsGiver vtable 0x69AAB4
    /// forwards to). The port runs the same line through
    /// [`crate::logic::inventory::instantiate`] and hands each item to the target:
    /// things go to [`crate::logic::death::Group::Backpack`], `money(N)` goes to the squad purse —
    /// money is a COUNTER in the original, never an inventory item (KDR-77 spec §5, and the same
    /// route [`Self::debug_give_set_to`] already takes).
    ///
    /// **[ДИЗ 0x53C890 case 11 → 0x53D3F0] `info(...)` creates no INVENTORY item — but it is
    /// not a no-op in the original.** The keyword `info` is lexer token 11 ([ДИЗ 0x5385D0]) and
    /// dispatches to `sub_53D3F0` with `v9 = nullptr` — the thing-acceptor slot never fires, so
    /// nothing is put into the target's things. Inside `sub_53D3F0` the SECOND token is the info
    /// KIND (`organization`=15, `human`/`trader`/`vehicle`=12..14, thing kinds 0..10; kind 1/11
    /// throw ParseError). Its jump table (`0x53D664`) covers 0..10 (Acceptor slot 4), 12..14
    /// (slot 3) and 15 (slot 2) — for `info(organization, X)` case 15 (0x53D61D) copies `X` and
    /// calls Acceptor slot 2 = `sub_632830`, which — when the give target is a fighter
    /// (`sub_516670(target) == 4`) — writes `{X, flag=1}` into the GLOBAL knowledge registry
    /// `dword_70F5C4` (`sub_5155F0` + `sub_56E5C0`; readers such as `sub_590DB0` clear the
    /// flag). So the original's `give(database_00)` (the Troll quest reward, `__sys.act:234`,
    /// five `info(organization,*)`) hands over no item, yet DOES flag five organization entries
    /// in that registry. The port does not model the registry yet and skips `info` — a named
    /// divergence, not original behavior; the inventory assertions of
    /// the KDR-103 test still match the original (no item appears there either). The reward
    /// report counters (`sub_624500`/`sub_624520`) sit in the FACTORY forwarders, so
    /// `info` never reaches the feed either — `exp(100)` remains the visible reward.
    ///
    /// ⚠️ **Which POCKET the original fills is not established** (`sub_53C890`'s holder layout is
    /// not disassembled far enough to name it). The port puts the items in
    /// [`crate::logic::death::Group::Backpack`] — the port's own choice of the one unbounded
    /// pocket, stated here rather than dressed up as a recovered fact, and named in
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
        // [ДАН] the resolver reads item_sets.txt (verified against kdgame.exe, see the doc
        // above): 62 of the 90 distinct give(...) names of the shipped acts are set names, and
        // NONE of the remaining 28 (dead data — `ann_letter`, `order_1`, `database_security`, …)
        // is carried by the five item tables either, so a table fallback would never fire where
        // the original is silent.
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
                // Полный журнал (спека 2026-09-07): info(...) кладёт запись в РЕЕСТР ЗНАНИЙ,
                // а не в инвентарь. ≙ акцепторы ThingsGiver `sub_632800/632830/632A20`: [ДИЗ
                // 0x53D3F0, таблица 0x53D664] вид записи выбирает архив и маску; `sub_516670
                // (this[2]) == 4` («цель — боец») здесь выполнено самим фактом найденного тела —
                // `body_by_sys_name`/`player_body` отвечают только бойцами. Дубль гасит сам
                // архив (`sub_56E5C0`), поэтому счётчик изменений двигается только на настоящем
                // добавлении — «В журнал добавлена запись» молчит на повторе, как у оригинала.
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

    /// ≙ `PoL::GiveMoneyAct` `0x631A90` → `sub_52C360(n)`: `n` is ADDED to the squad's one purse
    /// (`dword_70FBAC`, [`crate::logic::trade::Purse`]), which is why a negative argument is a fine
    /// and the shipped files spell `money(-50)`.
    ///
    /// `[ДАН]` zero calls in the 19 live `.act` files; the keyword is spelled 19 times across the
    /// whole directory, so a file promoted to live later finds the verb working.
    fn give_money(&mut self, amount: i32) {
        let before = self.purse.amount();
        self.purse.set(before.saturating_add(amount));
        eprintln!(
            "kdr level {}: money({amount}) -- purse {before} -> {}",
            self.level_name,
            self.purse.amount()
        );
    }

    /// ≙ `PoL::AlignmentAct` `0x631CD0`: the faction manager's writer `sub_577D30` called TWICE, as
    /// `(A,B,rel)` and `(B,A,rel)` — the symmetry lives inside
    /// [`Alignment::set_relation`](alignment::Alignment::set_relation).
    ///
    /// **TWO writes, and both are mandatory** (contract §4). The live table of THIS level answers
    /// the AI's «is he an enemy» question every frame, and the record in
    /// [`Campaign::push_alignment`](crate::logic::campaign::Campaign::push_alignment) is what makes
    /// the relation outlive the map: there the manager `sub_576080()` is itself global and simply
    /// keeps its state (`recon-script-06` §Q5), while this port re-parses `alignment.txt` on every
    /// level load and has to replay the log on top ([`GameScene::replay_alignment_overrides`]).
    ///
    /// **Строка в ленте (слушатель `sub_510CB0`, 2026-09-22).** Каждый односторонний вызов
    /// писателя, ГДЕ ОТНОШЕНИЕ РЕАЛЬНО СМЕНИЛОСЬ, печатает в ленту «{display A} - {display B} -
    /// {слово}»: гейт no-op ([ДИЗ 0x577DFD]) стоит выше рассылки, направление с первым именем
    /// «player» гасится самим слушателем ([ПСК 0x510CB0]) — поэтому акт с игроком даёт одну
    /// строку, пара без игрока — две, no-op — ноль. Направление снимается ДО записи тем же
    /// читателем, каким гейтится писатель ([`alignment::Alignment::writer_relation`]). Хвост
    /// писателя ([ПСК 0x577D30: `sub_50F660(0, 9, 0)`]) тоже перенесён —
    /// [`observers::ManagerEvent::FORCE_RELATION_CHANGED`]. ⚠️ У оригинала на каждое направление
    /// свой полный конвейер «печать → 0x23 → событие 9»; порт печатает оба направления подряд,
    /// а 0x23 рассылает после — видимого следа это не имеет, подписчиков нет ни у 0x23, ни у 9.
    fn set_alignment(&mut self, a: &str, b: &str, relation: alignment::Relation) {
        // Снято ДО записи — тем же читателем, каким гейтится писатель ([ДИЗ 0x577DFD]):
        // no-op-направление не печатает ничего и события 9 не шлёт.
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
        // Слушатель строк (`PrintForceRelationChange`, `sub_510CB0`) и хвост-событие 9 —
        // по одному на ИЗМЕНИВШЕЕСЯ направление, порядок направлений — как у актовых вызовов.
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
        // (N3): хвост `sub_577D30` — `if (a2 == "player") sub_577A20(this + 4, a3)`.
        // Писатель зовётся актом дважды (`(A,B)` и `(B,A)`), поэтому игроком может оказаться
        // любое из двух имён; рассылка уходит группе ВТОРОГО — разбор в
        // [`Self::notify_player_relation_changed`].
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

    /// ≙ `sub_5C9640` / `sub_5CA730` on the roster `sub_5CA090()` — the `force_` half of
    /// `PoL::HeroAct`, and only that half.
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

    /// ≙ `sub_5C62E0` — joining the squad THROUGH the roster check.
    ///
    /// `[ПСК]` the original's own order, `recon-script-06` §Вопрос 6: `sub_5CA0A0(name)` ("is this
    /// name in the roster of the admitted") comes FIRST, then `sub_516670(e) == 4` ("this is a
    /// person"), then the attachment `sub_5C6800(player, e)`. ⇒ **`add_hero(X)` for a name nobody
    /// ever wrote into the roster does nothing, silently**, and that is reproduced here rather than
    /// smoothed over.
    ///
    /// The port's equivalent of "attached to the player" is the body's TEAM: `team ==
    /// `[`squad::PLAYER_TEAM`] is what makes it selectable, take a turn and count as a fighter --
    /// the same translation [`GameScene::hack_body`] already makes for a hacked robot.
    ///
    /// ⚠️ **The new member arrives with no `items`.** [`crate::logic::squad::SquadMember::items`]
    /// carries the spawn-table columns a body is REBUILT from on the next map, and a body already
    /// standing on this one no longer has them — its equipment lives in
    /// [`PopulationPlacement::inventory`] by then. So a script-joined fighter keeps everything he is
    /// holding for this level and is re-equipped from `people.txt` on the next one. Recorded in
    /// `crates/kdgame/oracle/KNOWN_DIVERGENCES.md`; not a recon gap, a shape the port has and the
    /// original does not (there the entity itself travels).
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
        // Gates three and four of `sub_5C62E0`, in the original's own order. Both refuse SILENTLY
        // as far as the script is concerned -- the act just gets `false` back -- but both post a
        // `str_res` line, so the player is told why.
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
        // (а): имя подкоманды сюда НЕ пишется. У оригинала вступление (`sub_5C6780 →
        // sub_5287F0(e,4)`) контекст подкоманды УНИЧТОЖАЕТ (`[ДИЗ 0x528979] sub_51F9E0(e,0)`),
        // а ключ стороны `4` во враждебности — литерал `"player"` со стека `sub_5767A0`, не
        // подкоманда; прежняя запись `subteam = "player"` была изобретением порта без читателей.
        let member = crate::logic::squad::SquadMember {
            person: placement.sys_name.clone(),
            label: String::new(),
            items: Vec::new(),
            gait: placement.gait,
            stance: placement.stance,
            // `R4a2`: боец связывается со СВОИМ телом номером сразу. Тело уже стоит на карте —
            // вербовка его не создаёт, а переписывает младший байт слова живой записи
            // (`sub_5287F0`), — так что номер известен и меняться не будет.
            body: Some(index),
        };
        // `R4a1b`: сторона правится ОДНОЙ дверью — и строка тела, и младший байт слова записи
        // реестра ([`GameScene::recruit_into_player_squad`], там же адреса `sub_5287F0`).
        // `R5.4`: и заходит она через `sub_5C6780`, который ДО смены стороны спрашивает, был ли
        // отряд пуст, и пустому отряду выделяет новичка ([`GameScene::admit_into_player_squad`]).
        self.admit_into_player_squad(index);
        self.squad.members.push(member);
        // ⛔ **Портреты грузятся ОДИН РАЗ, на загрузке уровня** (`load_portraits`), и только для тел,
        // которые УЖЕ в команде игрока. Боец, вступивший позже скриптом, не попадал ни в один
        // список ресурсов — и владелец 2026-08-20 увидел ровно это: «у Джоба в HUD нет аватарки, и
        // в инвентаре тоже нет». `[ДАН]` тройка `Job.tga` / `Job_gray.tga` / `Job_dead.tga` в
        // поставке есть, картинки просто некому было открыть.
        //
        // Это тот же класс дефекта, что и «разовые пуши теряются при пересборке уровня» из
        // `HANDOFF.md`: состояние, сообщённое рендеру ОДНАЖДЫ, обязано переустанавливаться в каждой
        // точке, где мир меняется. Здесь — три состояния портрета для нового бойца; тот же путь
        // кормит и панель бойцов, и экран героя, и экран торговли (все три зовут
        // `hud::portrait_path`).
        for state in [
            crate::level::hud::PortraitState::Normal,
            crate::level::hud::PortraitState::Gray,
            crate::level::hud::PortraitState::Dead,
        ] {
            let logical = crate::level::hud::portrait_path(sys_id, state);
            self.ensure_picture(&logical);
        }
        // И большой портрет листа персонажа, по той же причине — иначе у позднего
        // бойца экран инвентаря снова остался бы без картинки.
        let big = crate::level::hud::hero_portrait_path(sys_id);
        self.ensure_picture(&big);
        // Реплики о пополнении: «я в деле» новичку, отклик — каждому остальному
        // ([`Self::broadcast_teammate_voices`]). ПОСЛЕ смены команды и после того, как новичок уже
        // в отряде: обход у оригинала идёт по команде 4, и новичок в ней уже состоит (его
        // пропускают сравнением с самим собой, а не отсутствием в списке).
        self.broadcast_teammate_voices(
            index,
            EntityEvent::TEAMMATE_COME,
            EntityEvent::TEAMMATE_NEW,
        );
        // [ДАН] Единственный ТЕКСТ у этого события — уведомление `aiu_join` «`%s` в команде.».
        // Субтитров у самих реплик нет вовсе: в `sounds.txt` лежат только имена `.wav`, ни ключа
        // локализации, ни строки. Имя — ОТОБРАЖАЕМОЕ, как и в вопросе о вербовке.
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

    /// ≙ `sub_5C71E0(msg)` внутри `sub_5C62E0`: показать «Взять %s в команду?» и не возвращаться,
    /// пока игрок не ответил. Порт возвращается сразу, а ждёт вместо него акт.
    ///
    /// `[ДАН]` подпись берётся ключом `gqs_add_hero` из `Scripts/Logic/str_res.txt`, и `%s`
    /// подставляется тем же приёмом, что у «выйти на уровень?» — `replacen`, потому что шаблон
    /// живёт в данных, а `format!` шаблон из данных не принимает.
    ///
    /// `false` — спросить не на чем (нет файла экрана), и тогда акт вступает без вопроса. Это же
    /// поведение у оригинала, когда `+108 == 0`: ветка `||` коротит до вступления.
    fn recruit_ask(&mut self, sys_id: &str) -> bool {
        if self.recruit_question.is_some() {
            return true;
        }
        let (width, height) = self.ui_canvas_i32();
        // `%s` — имя ОТОБРАЖАЕМОЕ, а не `sys_id`: `[ПСК]` `sub_5C62E0` берёт его через
        // `sub_52B5B0(HumanInfo)`, то есть тем же путём, каким подписывается говорящий в окне
        // реплики. У порта это уже снято на размещении ([`PopulationPlacement::display_name`],
        // локализованное `people.<sys_id>.name` из `locale2.txt`). Пусто — откатываемся на
        // `sys_id`, чтобы вопрос не остался без имени вовсе.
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

    /// Ответ, если он уже дан. Забрав его, окно убирается: следующий `add_hero` спросит заново.
    fn recruit_answer(&mut self) -> Option<bool> {
        let answer = self.recruit_question.as_ref()?.answer?;
        self.recruit_question = None;
        Some(answer)
    }

    /// ≙ скан Finder-акта bring-задачи (`sub_629260`/`sub_629330`): несёт ли
    /// сторона игрока ПРЕДМЕТ НАБОРА `item`.
    ///
    /// Имя в `bring(item, who)` — имя набора `Scripts/Logic/item_sets.txt`; оригинал разрешает
    /// его (`sub_5C6E70`) и парсит значение строки вещевым парсером, и КАЖДЫЙ вызов скрипта
    /// дёргает слот приёмника: `money(N)` сверяет накопленную сумму с кошельком отряда
    /// (`sub_628CB0`, знаковое `setle`), вещь — скан семи разрядов по (класс, имя-из-вызова)
    /// (`sub_628D50` → `sub_628E90`, точное `char_traits::compare`). Вопрос «Вы желаете отдать
    /// предметы?» гейтится флагом этого скана (`[ДИЗ 0x6293e8: cmp [var_1D8],0 … jz]`) — то,
    /// что разведка N5 §5 брала как «порт-решение», подтверждено дизассемблером (спека KDR-77
    /// §2; UNRESOLVED §7.3 разведки закрыт: `v11` — флаг Finder-акта).
    ///
    /// `false` — имени в `item_sets.txt` нет (`sub_537C60` промах: ни вопроса, ни импульса) или
    /// отряд не несёт/недоплачивает.
    ///
    /// **(баг 1):** скан идёт по ПЕРЕНОСИМЫМ слотам ([`Inventory::iter_items_outside`])
    /// — установленный имплант (группа 6, гнёзда тела) предметом набора не считается, и изъять
    /// его Тейкер тоже не может. См. заметку о расхождении в модуле [`crate::logic::bring`].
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

    /// ≙ `ThingsTaker` (`sub_628DF0` → `sub_628FA0`): исполнить набор БЕЗУСЛОВНО,
    /// по порядку строки (`sub_6294e7`: у Taker-акта нет ни суммы, ни флага): вещевой токен
    /// изымает ПЕРВЫЙ матч из хранилищ стороны игрока (`sub_51F670` + уничтожение), `money(N)`
    /// вычитает сумму из кошелька — изъятие ЧАСТИЧНОЕ (`sub_628CE0: sub_52BCE0() - N →
    /// sub_52F9E0`; выключатель денег гейтит только запись, [`Purse::set`]).
    fn take_from_squad(&mut self, item: &str) -> bool {
        let Some(checks) = crate::logic::bring::resolve_set_checks(&self.item_sets, item) else {
            return false;
        };
        let mut took_any = false;
        for check in checks {
            match check {
                crate::logic::bring::CarryCheck::Money(amount) => {
                    // Знаковое вычитание, как в оригинале (`sub eax, [arg]`): уйти в минус
                    // кошелёк не мешает — Finder не даёт вопроса при нехватке.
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

    /// **N5.** ≙ `sub_550A90(sub_5230E0("qqs_want_give_item"))` внутри `sub_629330`:
    /// «Вы желаете отдать предметы?», `[ДАН] str_res.txt:195`. Форма [`Self::recruit_ask`]
    /// буквально, минус `%s` — оригинал спрашивает одним и тем же ключом, что бы игрок ни нёс.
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

    /// Ответ, если он уже дан. Забрав его, окно убирается: следующая выдача спросит заново.
    fn bring_answer(&mut self) -> Option<bool> {
        let answer = self.bring_question.as_ref()?.answer?;
        self.bring_question = None;
        Some(answer)
    }

    /// ≙ `sub_5230E0`: ключ в собственную таблицу строк уровня (`str_res.txt`),
    /// промах — пустая строка (умолчание и поведение оригинала совпадают). Читает репортёр
    /// наград при составлении «Команда получила: …».
    fn str_res(&self, key: &str) -> String {
        self.strings.get(key).to_owned()
    }

    /// ≙ `sub_56E350(строка, 0)`: одна строка в ленту справа. Зовётся репортёром
    /// наград в кадр завершения хук-акта квеста — синхронно с тиком, как dispose записи отчёта
    /// у оригинала (`0x624440` → `0x624080` → `0x56E350`); поэтому это прямой вызов мира, а не
    /// опрос, каким KDR-81 пришлось читать дневник.
    fn post_feed_line(&mut self, line: &str) {
        self.post_message(line);
    }

    /// ≙ `sub_5C71A0` — увольнение из отряда, и оно правит СЛОВО ЖИВОЙ ЗАПИСИ.
    ///
    /// `[ДИЗ 0x5C71A0..0x5C71CA]` вся функция — двадцать с небольшим байт, и обе её половины
    /// перенесены буквально:
    ///
    /// ```text
    /// 0x5c71ad  call 0x516670          ; младший байт слова записи
    /// 0x5c71b2  cmp  eax, 4            ; ...ровно 4 -- иначе выйти, ничего не делая
    /// 0x5c71b5  jne  0x5c71cf
    /// 0x5c71bb  call [eax + 0x14]      ; слот 5 сущности
    /// 0x5c71bf  mov  [ebp + 0xc], 8    ; ВТОРОЙ АРГУМЕНТ = 8
    /// 0x5c71ca  jmp  0x5287f0          ; хвостовой переход в смену стороны
    /// ```
    ///
    /// `sub_5287F0` кончается перезаписью младшего байта живой записи — `[ДИЗ 0x528A3E call
    /// 0x516670]` (старый байт), `[ДИЗ 0x528A46 call 0x515A30]` (`and [ecx+8], ~байт`),
    /// `[ДИЗ 0x528A50 call 0x518F80]` (`or [ecx+8], байт`). Второй писатель того же перехода —
    /// `sub_589E10` («уволить героя»): `[ДИЗ 0x589F93: push 8; 0x589F96: call 0x5287F0]`.
    ///
    /// ⇒ увольнение — это `4 → 8` ([`registry::TEAM_CIVILIAN`]), и раздаёт его та же дверь, что и
    /// приём ([`Self::recruit_into_player_squad`]). До `R4a2b` порт правил только строку команды, а
    /// младший байт оставлял `0x04`: обход `walk(вид, 0x04, где)` продолжал бы выдавать уволенного
    /// как бойца отряда, а снос на заходе `sub_50B960(0x700, 0xFFFFFFFB, 0x3B0000)` возил бы его за
    /// игроком с карты на карту. Пока все обходы порта идут широкой маской `0xFF`, узкие вносят
    /// `R5`–`R9`.
    ///
    /// ⚠️ The original detaches an entity from a player OBJECT; this port has no owner pointer, it
    /// has a team string, so leaving is the inverse of [`Self::squad_add`]'s own translation: the
    /// body stops being the player's. Its team is emptied rather than set to anybody else's --
    /// [`turn::side_of_team`] answers `None` for an empty team, so the body simply takes no turn,
    /// and an empty `subteam` is nobody's enemy ([`PopulationPlacement::subteam`]'s own doc). Which
    /// side the original leaves the body on is not established, and choosing one would be
    /// prohibition 2. ⚠️ Соответствие бита `0x08` СТРОКЕ `alignment.txt` разведкой тоже не закрыто
    /// — но сам бит увольнения ею доказан, и это разные вопросы.
    ///
    /// # ⛔ `R5.3`: ворот `if_can_dismiss` на ЭТОМ пути нет, и заводить его было бы выдумкой
    ///
    /// Задача просила «завести ворота `if_can_dismiss` по байту `+108` описания». Проверка по
    /// оригиналу показала, что так это не устроено, поэтому ворота не заведены:
    ///
    /// * `[ПСК 0x589E10]` `if_can_dismiss` — **не признак, а КЛЮЧ СТРОКИ**: `sub_5230E0(врем,
    ///   "if_can_dismiss")` (тот же вызов, каким `sub_5C64B0` достаёт `gqs_can_not_add_hero`),
    ///   затем `sub_492000(врем, шаблон, имя героя)` и `sub_550A90(врем)` — показать окно «да/нет»
    ///   и вернуть ответ. `[ДАН]` `Scripts/Logic/str_res.txt:111` — `if_can_dismiss` = «Вы
    ///   действительно хотите уволить %s?». То есть это ВОПРОС ИГРОКУ в экране героя, а не отбор;
    /// * байт `+108` в этом узле читает не сам `sub_589E10`, а `sub_589B10`, и читает ПОСЛЕ
    ///   увольнения: `[ПСК 0x589B10]` `sub_46D2B0(экран, 0, гейт && *(описание+108) != 0)` —
    ///   это включение/выключение КНОПКИ экрана. У порта такого экрана нет вовсе;
    /// * а этот метод — порт `sub_5C71A0`, скриптовой дороги. Её единственный вызывающий
    ///   `[ПСК 0x5D11E0]` (`PoL::HeroAct`) делает `sub_5C6A50(имя)` → `sub_5C71A0(сущность)`, и
    ///   ни `+108`, ни вопроса на ней нет: `sub_5C71A0` целиком — это `cmp eax, 4` и хвостовой
    ///   `jmp 0x5287F0`.
    ///
    /// ⇒ поставь порт `cannot_dismiss` сюда — и скриптовый `remove_hero(player)` начал бы
    /// отказывать там, где оригинал его исполняет. Байт `+108` у порта уже читается там же, где у
    /// оригинала, — в подсчёте мест ([`Self::join_refusal`]); второй его читатель появится вместе
    /// с экраном героя.
    ///
    /// The roster half of `remove_hero` is NOT here: it lives in the act
    /// ([`crate::logic::pol::act_entity`]), which decrements the same counter `add_hero` raised —
    /// `[ДИЗ]` `0x5D1234 cmp byte ptr [esi + 9], al` → `0x5D1242 call 0x5CA730`. This method is the
    /// entity half alone, `sub_5C71A0`.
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
        // Реплики об уходе — зеркало пополнения, и так же ПОСЛЕ смены команды: уходящий из
        // команды 4 уже вышел, поэтому обход `broadcast_teammate_voices` его и не найдёт, а
        // `dismiss` он получает первым аргументом. Разбор — `recon-recruit-phrases.md` §4, пункт 3
        // («уже после снятия его из отряда»).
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

    /// The second half of `enable_level`/`disable_level`: ≙ `sub_534040(dword_70FC4C, …)` inside
    /// `sub_549CF0`, which rewrites the bit mask of the CURRENT map's active exit zones.
    ///
    /// ⚠️ **This port keeps no such mask.** The original caches one word on the world object and
    /// slot 9 (`sub_5498A0`) reads it back; here the same mask is DERIVED on demand, every time, out
    /// of the `.grid` the party is standing on ([`Self::party_joint_masks`]) — so there is nothing to
    /// invalidate and the very next question already sees the new answer. What this does, therefore,
    /// is recompute it and SAY so: the line in the terminal is how the owner sees the airlock of
    /// `_monorail.act` shut. The recompute goes through [`Self::open_exit_slots`], the same function
    /// [`Self::party_exit`] asks — one implementation, so a divergence between "what was announced"
    /// and "where the party may actually walk" is structurally impossible.
    fn refresh_exit_mask(&mut self) {
        let open = self.open_exit_slots();
        eprintln!(
            "kdr level {}: exit zones now open: {open:?}",
            self.level_name
        );
    }

    /// ≙ `sub_523B10` — hand the destination to the screen manager and return. It does NOT load the
    /// level, and neither does this.
    ///
    /// Contract §6: the name is parked in [`GameScene::pending_level_change`] and the switch
    /// happens at the END of [`GpuScene::tick`]. ⛔ Doing it here is impossible: this call is inside
    /// [`GameScene::pump_campaign`], i.e. inside the act queue's own tick, and the scene cannot
    /// replace itself while the queue is running on it.
    fn request_level(&mut self, destination: &str) {
        eprintln!(
            "kdr level {}: level({destination}) -- level change requested",
            self.level_name
        );
        self.pending_level_change = Some(destination.to_owned());
    }

    /// ≙ `sub_46AF10` → `sub_46BCE0` — the movie's name, with no path and no
    /// extension, handed to the playlist player; the player RUNS HERE (the original's nested
    /// loop) and only then does the caller continue.
    ///
    /// The port has no nested loop, so the player is RAISED as an overlay field
    /// ([`Self::movie`]) on this same scene, and the act (via
    /// [`crate::logic::pol::world::ScriptWorld::movie_playing`]) plus this whole tick hold
    /// until it is over. While it is up:
    ///
    /// * the film is a REAL [`FilmScene`] — the same `Openh264Source` + `.ogg` soundtrack
    ///   path the boot films use; `[ДАН]` all eight shipped `.bik` carry their
    ///   `.h264`/`.fps`/`.ogg` transcodes, so the old «перекодированы только три» no longer
    ///   explains anything;
    /// * the LEVEL THEME is cut for the duration (`stop_theme` ≙ KDR-126 +
    ///   [`MusicDirector::film_cut_theme`]) and comes back when the film ends
    ///   ([`Self::resume_level_theme`]);
    /// * the watched bit lands BEFORE the file is opened, ≙ the top loop of `sub_46BCE0`
    ///   ([`crate::logic::movies::mark_watched`]) — a campaign movie reaches the video
    ///   library the same way a library one does;
    /// * a film this port cannot open is a VISIBLE error (`Self::gpu_error` → the
    ///   diagnostic screen), never a silent «успешное прохождение».
    ///
    /// ⛔ Raising it cannot switch the scene (contract §6: this runs inside the act queue's
    /// own tick) and must not rebuild the level (the film freezes it, nothing behind the
    /// overlay may advance).
    fn play_movie(&mut self, name: &str) {
        // ≙ верхний цикл `sub_46BCE0`: пометка просмотренности — до открытия файла, из
        // КОПИИ имени с расширением, как она лежит в таблице роликов (`episode2.bik`).
        crate::logic::movies::mark_watched([format!("{name}.bik")]);
        let Some(source) = video::Openh264Source::open(&self.assets.film(name)) else {
            // Ошибка декодирования/отсутствия файла — ВИДИМАЯ ошибка: диагностический
            // экран следующего кадра, не «плёнка кончилась, играем дальше».
            let message = format!(
                "kdr level {}: movie({name}): нет перекодированного ролика Video/{name}.h264",
                self.level_name
            );
            eprintln!("{message}");
            self.gpu_error = Some(format!("movie {name}: no transcoded .h264 beside the .bik"));
            return;
        };
        // Тема уровня глохнет на время плёнки: KDR-126 `stop_theme` + знание плеера о
        // перерыве, чтобы после фильма она вернулась.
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

    /// Вопрос акта «плёнка ещё идёт?» — порт-правописание вложенного цикла
    /// `sub_46BCE0`. [`Self::movie`] снимается самим тиком кадра, когда плёнка доиграла
    /// или была пропущена (Space/Esc — §A10: мышь цикл оригинала не читает; политика
    /// TD-V01 внутри [`FilmScene`]).
    fn movie_playing(&self) -> bool {
        self.movie.is_some()
    }

    /// ≙ `WinGameAct` / `LooseGameAct`: raise the "the game is over" flag
    /// (`*(sub_5C3960() + 18) = 1`) and go to the victory screen (`off_6F28AC`) or raise the defeat
    /// modal over the main game screen (`off_6F20F4`/`off_6F27E4`).
    ///
    /// **Обе ветки доиграны.** Флаг — [`Self::game_ended`]; с этого кадра
    /// [`GpuScene::tick`] живёт веткой флага `sub_46B900` (`[ДИЗ 0x46bb21]`): ни кадра уровня,
    /// ни логики хода — только рендер и тик скриптовой очереди.
    ///
    /// * победа (`wingame`, такт 2 `0x630BA0`): `[ПСК]` `sub_47B240(sub_403D20(), off_6F28AC)` —
    ///   снос уровня уходом на экран победы; `off_6F28AC` = форма `CreditsMenu`
    ///   (`recon-menu-graph`). Смена отложена в [`Self::pending_shell_menu`] и исполняется в
    ///   хвосте [`GpuScene::tick`] — contract §6: зовёт нас тик очереди актов
    ///   ([`Self::pump_campaign`]), сцена не может заменить себя изнутри собственного тика.
    /// * поражение (`loosegame`, `0x6332F0`): `[ПСК]` спрятать виджет главного экрана
    ///   (`off_6F20F4`/`off_6F27E4` — HUD) и поднять модальное окно опций в РЕЖИМЕ 2
    ///   (`Screens::show(7)` + `setMode(2)`) — окно «загрузись или уходи»:
    ///   [`Self::open_end_of_game_dialog`].
    ///
    /// ⚠️ Панель `SaveLoad` у окна не рисуется, и «ok» у порта значит «уход в главное меню», а не
    /// «загрузить сейв»: сейвовой системы в порту нет (расхождение записано в
    /// `oracle/KNOWN_DIVERGENCES.md`, раздел `wingame`/`loosegame`).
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

    // -- D1: the six walking verbs ---------------------------------------------------------------

    /// **Task D1.** ≙ `PoL::MovePersonAct::start` (`0x633810`), step for step. The order of the
    /// give-ups is the original's, not a convenience: a name that resolves to nobody is checked
    /// before the coordinates are, and the coordinates before the path.
    ///
    /// 1. `sub_5C6A50(sys_id)` — a sweep over the level's entities comparing `entity->info->sysId`.
    ///    ⚠️ **`sys_id`, not the display name**, and the port's own equivalent is
    ///    [`PopulationPlacement::sys_name`], which is what `disappear`/`spawnz` already key on.
    /// 2. a [`MoveTarget::Zone`] is resolved by `sub_633720`
    ///    ([`crate::logic::grid::Grid::named_cell`]); a name no cell carries gives up.
    /// 3. `0 <= x < width && 0 <= y < height`, against the grid's own size.
    /// 4. a body already standing on the target cell gives up (`sub_6336F0`).
    /// 5. `sub_55C2E0(entity, x, y, &path)` builds the route; **an empty route gives up, silently
    ///    and with no error of any kind** — this port's equivalent is
    ///    [`crate::logic::path::PassField::path_to`].
    /// 6. the three movement parameters are overwritten from the `3 * gait` row and the old ones
    ///    kept ([`MoveGait::parameters`], whose doc carries the bytes).
    /// 7. `sub_5AD870(entity, path, 0x80020)` builds the activity —
    ///    [`Self::start_move_along`] with [`activity::MASK_MOVE_SCRIPT`].
    ///
    /// п.2-бис: ходьбы ПЕР-ТЕЛЬНЫЕ (как муверы оригинала на сущностях) — `|`-группа,
    /// ходящая два тела разом (`[ДАН]` `_helen.act:23`, до шести `runz` одновременно),
    /// идёт здесь ПАРАЛЛЕЛЬНО, без пошаговой очереди. Новый скриптовый заказ телу с живой
    /// ходьбой заменяет её (слот 7 `sub_448EA0`); заказы разным телам не взаимодействуют.
    fn script_move(
        &mut self,
        sys_id: &str,
        target: crate::logic::pol::world::MoveTarget<'_>,
        gait: crate::logic::pol::world::MoveGait,
    ) -> Option<crate::logic::pol::world::ScriptMove> {
        use crate::logic::pol::world::MoveTarget;

        // Step 1. `sub_5C6A50` walks the WHOLE entity list and takes the first match; a body this
        // port has marked gone is no longer on that list at all (`Self::is_gone`).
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
        // Step 2. The zone form. `sub_633720` answers the FIRST cell carrying the name, in the
        // original's own storage order -- see `Grid::named_cell` for why that is not file order.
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
        // Step 3. The bounds check, against `dword_70FC4C+4`/`+8`.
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
        // Step 4. Already there.
        let start_hex = self.body(body).hex;
        if start_hex == target_hex {
            eprintln!(
                "kdr level {}: script move: {sys_id} already stands on ({x},{y})",
                self.level_name
            );
            return None;
        }
        // Step 5. The route. `sub_55C2E0` is preceded by `sub_55C270(entity, 0, 0, 3)` -- a fresh
        // flood -- which is what recomputing the field here is.
        // Занятость — walkерная: скриптовая езда техники (и пеший скрипт) строится
        // той же волной, что и приказ игрока (полоса корпуса — [`Self::cut_path_at_swept_blockade`],
        // враги не занимают клетки ТЕХНИКЕ стороны игрока), — см. [`Self::walker_occupancy`].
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
        // «доехал и встал»: полоса корпуса — тот же постфильтр, что у приказа игрока.
        let path = self.cut_path_at_swept_blockade(body, path);
        // Step 6. The gait row, and what it displaced.
        let saved = self.script_apply_gait(body, gait)?;
        // Step 7. The activity. On the (diagnosed) refusals `start_move_along` still has --- no
        // movement snapshot, no measurable clip speed --- the parameters go straight back, so a
        // body that could not be walked is not left crouching for the rest of the level.
        if !self.start_move_along(body, &path, activity::MASK_MOVE_SCRIPT) {
            self.script_restore_gait(saved);
            return None;
        }
        Some(saved)
    }

    /// **Task D1.** ≙ `activity->isRunning()` in `PoL::MovePersonAct::update` (`0x633AB0`).
    ///
    /// п.2-бис: пер-тельный слот [`Self::active_movements`] стоит за актом `+64`: «идёт»
    /// значит «у ЭТОГО тела есть живая ходьба». Замена ходьбы того же тела более новым заказом
    /// видна акту как «идёт» (акт подождёт НОВУЮ ходьбу — расхождение с опросом собственной
    /// цепочки `+64`, куда более старый акт увидел бы «не идёт»; на шипнутых данных перекрывающих
    /// заказов одному телу нет).
    fn script_move_running(&self, body: usize) -> bool {
        // п.2-бис: ходьба ПЕР-ТЕЛЬНАЯ — «идёт» значит «у этого тела есть живой слот».
        // Очереди из п.2 больше нет: заказы разных тел идут параллельно, как у оригинала.
        self.active_movements
            .iter()
            .any(|active| active.index == body)
    }

    /// **Task D1.** ≙ the restore half of `PoL::MovePersonAct::update` (`0x633AB0`):
    /// `sub_545F70`/`sub_545FC0`/`sub_5460C0` with the act's own saved `+52/+56/+60`, then the
    /// activity is released.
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

    /// ≙ `sub_630F10`: настоящий выстрел `shooter → target` — тот же полный
    /// путь, что у игрока и ИИ ([`Self::fire_between`], слот 7): камера выстрела,
    /// трассер, время полёта, урон, расход патронов.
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

    /// ≙ `sub_631170`: активность выстрела ещё жива. У сцены одна активная
    /// стрельба ([`Self::active_shot`]) — её наличие и есть «ещё идёт».
    fn script_shot_running(&self, _shooter: &str) -> bool {
        self.active_shot.is_some()
    }

    /// kill-режим ≙ `sub_518BC0(цель, виновник)` из `sub_631170` —
    /// безусловная гибель с полным здоровьем. [`Self::debug_kill_body`] стоит ровно на
    /// этом пути (`retire_dead_body`'s док сам называет его скриптовой дверью
    /// `sub_631170`): оповещение `3` с виновником, реплика смерти, стратегия гибели,
    /// снятие записи.
    fn script_kill_by(&mut self, target: &str, perpetrator: Option<&str>) {
        // Акт держит `runtime::with`; гибель оповещает кампанию тем же `with` —
        // поэтому заявка кладётся в очередь и исполняется кадром ниже.
        self.script_kill_queue
            .push((target.to_owned(), perpetrator.map(str::to_owned)));
    }

    /// ≙ `sub_5C6A50(name)` → `sub_5164E0` → `sub_546990(e)` — where the body carrying this
    /// `sys_id` is RIGHT NOW.
    ///
    /// "Right now" and not "where its placement says": a body in the middle of a walk lives on
    /// [`ActiveMovement::body`] and its [`PopulationPlacement::position`] is only written back when
    /// the walk ends ([`Self::advance_active_movement`]). The original has no such split — the
    /// entity IS the walker — so asking the placement would park a `camfollow` on the hex the body
    /// set off from, which is the very defect [`Self::advance_camera_take`] exists to avoid.
    ///
    /// ⚠️ **A CORPSE is not an answer, and that is `[ВЫВ]` from the original's own structure rather
    /// than a measurement.** Whether `sub_5C6A50`'s iterator (`sub_5205F0(reg, it, 0x700, 0xFF, …)`)
    /// still yields a dead entity is not established anywhere in the recon. It cannot be yielding
    /// one, though: the death emitter `sub_5D0020` files the victim's position in the map that
    /// `camfocus`'s SECOND step reads, and that step only ever runs when the FIRST one missed — so a
    /// registry that kept its dead would make the original's own write unreachable. Named in the D2
    /// report as an inference, not a fact.
    ///
    /// The test that `debug_kill_body` leaves behind is why this asks for
    /// [`PopulationPlacement::corpse`] as well as [`Self::is_gone`]: the death seam lays a corpse
    /// without emptying the HP pool, and `is_gone` is the HP question.
    ///
    /// `R4c`: у погибшего человека сюда доходить уже нечему — смерть снимает его запись, и
    /// обход его не выдаёт вовсе. Проверка по `corpse` остаётся живой для сущности, чья стратегия
    /// гибели слот отдавать ОТКАЗАЛАСЬ ([`crate::logic::death::DeathStrategy::FeralCar`]): она
    /// после гибели лежит в реестре дальше, и `sub_5C6A50` выдал бы её.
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

    /// ≙ `sub_4315D0(objects, name)` → the record's `+372/+376/+380`.
    ///
    /// `[ВЫВ]` those three consecutive floats are read here as the object's world POSITION, which
    /// is what `docs/audit/recon-script-04-acts.md` §Q9 calls them; in this port that is the
    /// translation of the placement matrix ([`crate::logic::objects::LevelObject::world`], row
    /// vectors, elements 12/13/14 — the same three [`GameScene`]'s own effect placements read).
    ///
    /// ⚠️ **The FIRST placement of the name wins**, because names repeat: `h_house` places two
    /// different doors both called `edoor` ([`objects::LevelObjects::by_name`]'s own doc). The
    /// original's `sub_4315D0` is a single-answer find over the same list, so first-wins is its
    /// behaviour as well as this port's.
    fn object_position(&self, name: &str) -> Option<[f32; 3]> {
        let object = self.level_objects.by_name(name).next()?;
        let position = [object.world.0[12], object.world.0[13], object.world.0[14]];
        position
            .iter()
            .all(|value| value.is_finite())
            .then_some(position)
    }

    /// ≙ `sub_494300(cameraman, point, seconds)` — `Cameraman::MoveTo`, reached here through the
    /// scene's own [`Self::center_camera_on_over`], i.e. through the same
    /// [`crate::logic::camera_focus::choose_focus_direction`] search (`sub_4939E0`) every other
    /// focus in this port goes through.
    ///
    /// ⚠️ **This does nothing but aim, and that is deliberate.** `sub_494300` is a leaf: it clears
    /// the cameraman's key track and lays a new one. It does not touch `CameramanImp`'s activity
    /// take, it does not lock the player out, and it does not announce anything. So neither does
    /// this — a scripted flight is an ordinary [`Camera::fly_to`], and the first thing the player
    /// does with mouse or keyboard cancels it ([`Camera::cancel_flight`]), exactly as it cancels
    /// every other flight in this port.
    ///
    /// ⛔ **Who wins when the script and the player want the camera at once is NOT settled here.**
    /// An earlier revision of this method suspended [`Self::camera_take`] "because the script just
    /// spoke"; that is an architectural decision nobody measured, and it silently broke the follow
    /// this port already had. What the original does with the mouse during a scripted move is not
    /// disassembled anywhere, and a cutscene locks input by a different mechanism entirely
    /// (`ScriptSceneScreen`, task D3). Named in the D2 report as an open question for the
    /// coordinator rather than answered here (`docs/REGLAMENT.md` §2, prohibition 2).
    fn camera_move_to(&mut self, point: [f32; 3], seconds: f32) {
        self.center_camera_on_over(point, seconds);
    }

    /// D3 ≙ `sub_6341B0` (`0x6341B0`): the scene waits for the `"LoadingScreen"` widget to go.
    /// [`crate::logic::script_scene::ScriptSceneMode::gate_open`] carries the whole reading of
    /// that function, including why a level scene of this port answers "open".
    fn scene_gate_open(&self) -> bool {
        crate::logic::script_scene::ScriptSceneMode::gate_open(self.screens)
    }

    /// D3 ≙ `SceneLock::SceneLock` (`sub_634B80`): one more `sscene` is running.
    ///
    /// The `game.anispeed` the mode asks for travels back out and is installed through
    /// [`Self::set_anispeed`], because a live change has to re-scale the bodies' MEASURED
    /// root-motion speeds and only the scene can do that.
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

    /// D3 ≙ `SceneLock::~SceneLock` (`sub_634BB0`).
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

    /// **E1** — вся первая половина `sub_62FCD0`/`sub_550FB0` лежит в
    /// [`GameScene::show_say_window`], здесь только шов.
    fn say_show(&mut self, who: &str, phrase_key: &str) -> bool {
        self.show_say_window(who, phrase_key, crate::logic::say::SayOwner::Act)
    }

    /// **E1** ≙ жетон `DialogScreen+92`: пока `true`, вся очередь скриптовых актов стоит.
    fn say_window_open(&self) -> bool {
        self.say_window.as_ref().is_some_and(|window| window.open)
    }

    /// **E1** ≙ уборка после возврата из вложенного цикла.
    fn say_finish(&mut self) {
        self.finish_say_window();
    }
}

/// Хелперы и порт-онли швы bring-тракта методы [`GameScene`] (не [`ScriptWorld`]),
/// потому что их зовут только сцена и приёмка.
impl GameScene {
    /// `spawnz(X)` — ≙ spawner slot 12 `sub_54B490`, the entry `PoL::SpawnAct::execute`
    /// (`sub_630730`) calls and the only caller it has in the whole binary. Answers how many bodies
    /// were put on the map.
    ///
    /// Every row of all three sections whose `phase` cell is EMPTY and whose `sys_id` equals `sys_id`
    /// is seated, with the `quantity` the table states — see
    /// [`crate::logic::spawn_runtime::spawn_by_sys_id`] for both filters and for why no difficulty
    /// scale and no "killed earlier" veto apply here. `[ДАН]` `h_house` carries `specops` TWICE, so
    /// `spawnz(specops)` puts SEVEN bodies down in one call.
    ///
    /// # What a body has to become before it exists
    ///
    /// A `PlacedCharacter` is not yet a body of this port: it needs a
    /// [`PopulationPlacement`] (every stat, pocket and pool read off `people.txt`/`tech.txt`), a
    /// drawn [`PlacedCharacterInstance`] with its skin and clips, its stance clip pools, and its
    /// portrait if it is the player's. All of that is [`load_population`]'s work, done against tables
    /// that do not outlive it — so rather than a second, divergent copy of that loop, the whole
    /// function is run again for this one pass ([`ScriptedSpawn`]) and its output APPENDED.
    ///
    /// `R4a1`: новые тела не «дописываются в хвост», а получают номера от РЕЕСТРА — первые
    /// свободные, начиная с единицы (`[ДИЗ 0x516EB7..0x516ECC]`). Номер, освобождённый `disappear`
    /// этой же сцены, выдаётся заново; прежнего смещения на длину списка здесь больше нет. Номера
    /// уже стоящих тел при этом не двигаются: слот занят — значит занят.
    ///
    /// Новые рисуемые фигуры по-прежнему смещаются на длину списка, в который они попадают:
    /// `PreparedLevel::characters` — это отдельная нумерация, и перевод в неё делает
    /// [`Self::drawn_body`].
    ///
    /// Dropping [`Self::gpu`] is what puts them on screen: the next [`GpuScene::render`] rebuilds
    /// the GPU level from the edited [`Self::prepared`]. One rebuild per frame at most, however many
    /// verbs ran on it.
    pub(in crate::level::scene) fn script_spawn(&mut self, sys_id: &str) -> usize {
        let Some(grid) = self.grid.as_ref() else {
            eprintln!(
                "kdr level {}: spawnz({sys_id}) -- no grid, nothing can be seated",
                self.level_name
            );
            return 0;
        };
        let occupied = self.live_occupancy(grid);
        // Номера корпусов техники ДО спавна — чтобы после `seat_bodies` опознать
        // ИМЕННО новый корпус для подбора ждущего экипажа исчезнувшего носителя.
        let vehicles_before: Vec<usize> = self
            .entities
            .walk(
                registry::KIND_VEHICLE,
                registry::ANY_TEAM,
                registry::ANY_PLACE,
            )
            .map(|(number, _)| number)
            .collect();
        // Жребий берётся из ТОГО ЖЕ генератора, что и всё остальное — у движка он
        // один на процесс (`dword_702B40`/`dword_702B44`, `crate::logic::rng`), и отдельного
        // «зерна на проход» у скриптовой расстановки не существует. Прежняя запись выводила зерно
        // из имени уровня и числа уже стоящих тел; это была выдумка порта, заведённая, пока
        // считалось, что поток обязан быть воспроизводимым.
        let level_name = self.level_name.clone();
        let assets = Rc::clone(&self.assets);
        let system_config = self.system_config.clone();
        let mut rng = self.rng;
        let mut diagnostics = BTreeSet::new();
        let population = load_population(
            &assets,
            &level_name,
            grid,
            // Unused on this path: `spawn_by_sys_id` hands the seating loop the literal `-1`
            // itself, never the campaign phase.
            0,
            None,
            None,
            &system_config,
            Some(ScriptedSpawn { sys_id, occupied }),
            &mut rng,
            &mut diagnostics,
            // `R8`: `incoming` здесь `None`, тела отряда не читаются — реестр передаётся ради
            // единой подписи.
            &self.entities,
            // На этом пути пятого правила в списке нет (`spawnz`), счётчики не
            // читаются и не пишутся — синглтон передаётся ради единой подписи.
            &mut crate::logic::kills::Kills::new(),
            // U7: на скриптовом проходе полосы нет (бар разрушен вместе с конструктором
            // кадра), счёт не важен — оба аргумента ради единой подписи.
            0,
            &mut ignore_load_progress,
        );
        self.rng = rng;
        for diagnostic in diagnostics {
            eprintln!("kdr level {level_name}: spawnz({sys_id}): {diagnostic}");
        }
        let placed = population.placements.len();
        if placed == 0 {
            // Not an error, and the original reports none: a `sys_id` this map's table does not
            // carry — or carries only with a phase cell — places nothing (recon 09 §4.3).
            eprintln!("kdr level {level_name}: spawnz({sys_id}) -- 0 bodies");
            return 0;
        }
        // The same two offsets the level load applies for the same two reasons -- see the
        // `kind_offset`/`character_offset` block in `load_from_bytes_with_trace_and_phase_and_incoming`.
        let kind_offset = self.prepared.character_kinds.len();
        let character_offset = self.prepared.characters.len();
        let mut placements: Vec<Option<PopulationPlacement>> =
            population.placements.into_iter().map(Some).collect();
        if kind_offset > 0 {
            for placement in placements.iter_mut().flatten() {
                placement.drawn_prop_kind = placement.drawn_prop_kind.map(|k| k + kind_offset);
            }
        }
        // The scripted pass resolved its own kinds from an empty cache, so a model
        // the level ALREADY knows comes back with a second, freshly appended index. `or_insert`
        // keeps the one the scene already hands out: both draw the same `.SKIN`, and the older
        // index is the one every `drawn_prop_kind` on the map was measured against.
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
                // A skin the GPU layer refuses is not a reason to lose the bodies themselves: they
                // stand, walk and shoot off their own registry entries, and only the picture is
                // missing. Diagnosed rather than swallowed.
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
        // R3: скриптовая расстановка кладёт тела в ТОТ ЖЕ общий список, что и загрузка карты —
        // у оригинала обе идут через фабрики `EntityBuilder`, а те кончаются регистрацией
        // (`sub_516E90`).
        //
        // `R4a1`: номера ей выдаёт тот же реестр, и выдаёт он ПЕРВЫЕ СВОБОДНЫЕ
        // (`[ДИЗ 0x516EB7..0x516ECC]`). Прежнего «смещения на длину списка» здесь больше нет и быть
        // не может: `disappear` этой же сцены освобождает номера, и они переиспользуются — ровно
        // это и меряет `logic_registry_wiring` на вступительной сцене `h_house`.
        //
        // `R4a2`: перекладывать четыре хранилища из сцены и обратно больше не нужно — тело
        // целиком садится в свою запись одним `add`.
        let mut pass_stock = population.trader_stock;
        seat_bodies(
            &mut self.entities,
            &population.entities,
            placements,
            population.stance_pools,
            &pass_drawn,
            &mut pass_stock,
            // `R8`: скриптовая расстановка не возит отряд — предвыделенных слотов нет, всем
            // телам достаются освободившиеся номера.
            &population.preassigned,
        );
        // Скриптовый проход разбирает свои виды в СВОЁМ кеше — сцена продлевает им
        // свой, чтобы смена класса на живой карте не перечитывала разобранное.
        for (key, pool) in population.clip_caches.pools {
            self.clip_caches.pools.insert(key, pool);
        }
        for (key, clip) in population.clip_caches.clips {
            self.clip_caches.clips.insert(key, clip);
        }
        for (key, species) in population.clip_caches.species {
            self.clip_caches.species.insert(key, species);
        }
        // The bodies are on the map; the picture catches up on the next frame.
        self.gpu = None;
        // (живой прогон 09.09 вечер-4): если этим же скриптовым прогоном «уехал»
        // носитель (`disappear` положил его экипаж в [`Self::respawn_crew`]), первый
        // заспавненный корпус техники ЗАБИРАЕТ ждущих пассажиров — трамвай телепортируется
        // `disappear(city_bus_02) & spawnz(city_bus_02a)`, и боец «едет» с ним: фигуры остаются
        // запаркованными, выделение и HUD не меняются. FIFO: порядок `spawnz`-ов в акте совпадает
        // с порядком `disappear`-ов.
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

    /// Contract §4: the relations the script has set, replayed on top of the `alignment.txt` this
    /// level has just parsed.
    ///
    /// **Тихий resync: строк в ленту не пишет.** Ставит отношения напрямую через
    /// [`alignment::Alignment::set_relation`], минуя [`Self::set_alignment`], — и тем самым
    /// минуя слушателя строк `sub_510CB0`. Так и у оригинала: менеджер `sub_576080()` глобален
    /// и просто ДЕРЖИТ отношение, никакой перезаписи при входе на уровень у него нет, печатать
    /// нечего.
    ///
    /// In the original there is nothing to replay — the faction manager `sub_576080()` is itself a
    /// global and simply keeps what `sub_577D30` wrote (`recon-script-06` §Q5: «отношения переживают
    /// уровень»). This port re-reads `Scripts/Logic/alignment.txt` on EVERY level load
    /// ([`load_population`]), which would forget every `alignment(...)` the campaign ever ran the
    /// moment the party walks through a door; so the campaign keeps the log
    /// ([`crate::logic::campaign::Campaign::alignment_overrides`]) and this puts it back, in the
    /// order it was written.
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

    /// Изъять ОДИН экземпляр вида+имени (`sub_628FA0`: первое совпадение — слот освобождается,
    /// предмет уничтожается). Порядок тел — порядок реестра сущностей оригинала.
    ///
    /// **(баг 1):** скан тоже идёт по переносимым слотам
    /// ([`Inventory::iter_items_outside`]): установленное в гнезде (группа 6) — часть тела,
    /// Тейкер его не трогает никогда.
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
