//! Мост скриптового мира: `impl ScriptWorld for GameScene` и вспомогательные входы.

use crate::level::scene::*;
use crate::logic::placement::PopulationPlacement;
use crate::logic::pol::world::RecruitAsk;
mod movement;
mod spawn;
mod squad_rejoin;

// Единственная настоящая реализация взгляда скрипта на мир.

/// Мост скрипта к миру: сцена ЕСТЬ мир (`GameScene::pump_campaign` отдаёт `self` вниз).
/// ≙ глобалы, через которые акты оригинала достают уровень: реестр сущностей (`sub_5C6A50`), спавнер (`dword_70FD74`), менеджер фракций (`sub_576080`), ростер (`sub_5CA090`), менеджер экранов (`dword_70D3F4`); у порта вместо глобалов — `GameScene`.
impl crate::logic::pol::world::ScriptWorld for GameScene {
    /// ≙ слот 12 спавнера `sub_54B490`, см. `GameScene::script_spawn`.
    fn spawn_by_sys_id(&mut self, sys_id: &str) -> usize {
        self.script_spawn(sys_id)
    }

    /// ≙ `PoL::DisappearAct` `0x633460`: `while (e = sub_5C6A50(X)) sub_5C6960(e);` — ЦИКЛ: уходит КАЖДОЕ тело с этим `sys_id` (на `h_house` `disappear(controller)` берёт и лёгкого, и среднего).
    /// Это не смерть (`recon-script-09` §5): ни события смерти, ни трупа, ни записи в списках убитых.
    /// Исчезнувшее тело исчезает ПО-НАСТОЯЩЕМУ: `{ПСК 0x51F590}` удаление из реестра обнуляет слот и тут же зовёт удаляющий деструктор (`[ДИЗ 0x51F5C2: mov dword [eax+edx*4],0]`, `[ДИЗ 0x51F5CD: call [eax]]`); «отцепить, но оставить жить» нет.
    /// После глагола слот свободен, тела нет, обращение по прежнему номеру отвечает «нет такого». Смерти это НЕ касается: там тело только помечается, разбирает путь смерти.
    /// Имя, которого никто не носит, ничего не снимает и не ошибка — цикл оригинала просто не стартует.
    fn disappear(&mut self, sys_id: &str) -> usize {
        let bodies: Vec<usize> = self
            .bodies()
            .filter(|(_, placement)| placement.sys_name == sys_id && !placement.is_gone())
            .map(|(number, _)| number)
            .collect();
        self.disappear_numbers(&bodies);
        eprintln!(
            "kdrport level {}: disappear({sys_id}) -- {} body(ies) taken off the level",
            self.level.name,
            bodies.len()
        );
        bodies.len()
    }

    /// ≙ `PoL::DestructAct` `0x630D10`: `ExpMan` слот 6 `(имя, 10000.0f)` — дескриптор с `radius =
    /// 0` ([`crate::logic::pol::act_entity::DESTRUCT_DAMAGE`], константа декоративна: нулевой
    /// радиус снимает сравнение с прочностью, см. [`objects::LevelObjects::smash_unconditionally`]
    /// про сверку с кэшем `sub_430BD0`) ⇒ разрушить объект по имени. Обычно
    /// `Self::destroy_object` с фильтром фазы 2 (первая неразрушенная destructible-запись имени),
    /// возврат игнорируется. Если путь отказал ПО ПРОЧНОСТИ (нет `hitpoints`/`crushtype`:
    /// `depot01a` на freezone — решётка `usekey=picklock`, единственный выход Томаса,
    /// `__sys.act:131`), script-причина всё равно разрушает: скрыть дроу, освободить гексы, взвести
    /// `+400`; шаги (2)–(4) повторяют хвост `Self::destroy_object`, ЭФФЕКТЫ ТОЖЕ: у радиуса 0
    /// `sub_430BD0` гейтит фазу 2 только `+236`/`+400`/`+401`, где `+401 = !(desc+24 & 0x80)`
    /// (`sub_436100`), а `0x80` ← `0x200` части (`sub_4372E0`) ← ключ `invisible=yes` (`sub_42B440`)
    /// — прочность не спрашивается, и хвост `sub_4368E0` → `sub_4A03B0` играет эффект материала.
    /// `{ДАН}` лифты `delichi_lift_1..4` на `delichi_1` (ВЗ): `CrushType Blast` без `hitpoints` —
    /// без эффектов скрипт «взрывал» их молча. `{ДАН}` глагол встречается 15 раз в пяти `.act`.
    fn destruct(&mut self, name: &str) {
        if let Some(centre) = self.destroy_object(name, "script", None) {
            eprintln!(
                "kdrport level {}: destruct({name}) -- разрушен, центр {centre:?}",
                self.level.name
            );
            return;
        }
        // Обычный путь отказал: различаем «уже разрушена» (одноразовость +400, повтор ничего не делает, как у оригинала) от «не прошла по прочности».
        if self.objects.level.is_destroyed(name) {
            eprintln!(
                "kdrport level {}: destruct({name}) -- уже разрушена, повтор ничего не делает",
                self.level.name
            );
            return;
        }
        let Some(placement) = self.objects.level.smash_unconditionally(name) else {
            eprintln!(
                "kdrport level {}: destruct({name}) -- записи с таким именем на карте нет",
                self.level.name
            );
            return;
        };
        // Та же память карт, что у взрыва.
        crate::logic::destroyed_memory::record_destroyed(&self.level.name, name);
        let object = self
            .objects
            .level
            .get(placement)
            .expect("индекс из smash_unconditionally всегда валиден");
        let crush = object.crush_type;
        let at = [object.world.0[12], object.world.0[13], object.world.0[14]];
        let aabb = object.box_aabb();
        // (2а) Стекло режется на осколки ДО скрытия меша, как в `Self::destroy_object`.
        if crush == objects::CrushType::Glass {
            self.spawn_glass_shards(placement, name, None);
        }
        let object = self
            .objects
            .level
            .get(placement)
            .expect("индекс из smash_unconditionally всегда валиден");
        // (2) Скрыть меш — приём хвоста destroy_object: опустошить геометрию дроу разрушенной записи в слепке и пересобрать уровень следующим кадром.
        let draw_indices: Vec<usize> = self
            .objects
            .object_draws
            .get(&placement)
            .into_iter()
            .flatten()
            .copied()
            .collect();
        let mut hidden = 0;
        if !draw_indices.is_empty() {
            let draws = Arc::make_mut(&mut self.world.prepared.draws);
            for draw_index in &draw_indices {
                draws[*draw_index].indices.clear();
                hidden += 1;
            }
        }
        self.world.invalidate_gpu();
        // (3) Освободить гексы, если объект в реестре проходимости; когда реестр отвечает мимо
        // (клетка зовётся иначе) — ПО СЛЕДУ РАЗМЕЩЕНИЯ: AABB (или центр+кольцо без `box_size`) →
        // гексы → [`doors::write_edges`] open=true. Кейс `destruct(depot01a)` на freezone: клетка
        // (4,26) несёт `ManObjName:griddoor` (реестр), размещение зовётся `depot01a`, lookup пуст,
        // `force_open` молчит — путь Томаса (377 → 1477) заперт. Вокруг решётки ПРОХОДНО (рёбра
        // (4,26) нулевые, {ПСК} волной); запечатку ставит реестр на загрузке, поднимает её запись
        // открытых рёбер `sub_437170`, как ForceOpen.
        let mut traced_cells: Vec<(usize, usize)> = Vec::new();
        let mut placement_traced = 0usize;
        if let Some(grid) = self.world.sealed_grid.as_ref() {
            traced_cells = placement_trace_cells(grid, object);
        }
        if let Some(grid) = self.world.sealed_grid.as_mut() {
            let opened_by_name = !self.objects.doors.cells().cells(name).is_empty() && {
                let opened = self.objects.doors.force_open(name, grid.door_edges_mut());
                if opened {
                    self.overlay.invalidate();
                    eprintln!(
                        "kdrport level {}: разрушение {name:?} освободило его гексы (sub_4368E0)",
                        self.level.name
                    );
                }
                opened
            };
            if !opened_by_name && !traced_cells.is_empty() {
                doors::write_edges(grid.door_edges_mut(), &traced_cells, true);
                self.overlay.invalidate();
                placement_traced = traced_cells.len();
                eprintln!(
                    "kdrport level {}: destruct({name}) -- реестр по имени молчит; запечатка снята \
                     ПО СЛЕДУ РАЗМЕЩЕНИЯ: {} гекс(ов) {traced_cells:?} (sub_437170, open)",
                    self.level.name,
                    traced_cells.len(),
                );
            }
        }
        // (4) Звук и визуал по материалу — общий хвост `sub_4A03B0`; скрипт без точки удара.
        let debris = self.play_destruction_effects(crush, at, aabb, None, name);
        eprintln!(
            "kdrport level {}: destruct({name}) -- script-разрушение без прочности: материал \
             {crush:?}, центр {at:?}, скрыто дроу {hidden}, обломков {debris}",
            self.level.name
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

    /// ≙ `PoL::DoorAct::start` `0x62FFA0`: найти объект, проверить свойство двери, двинуть, взять
    /// ДЛИТЕЛЬНОСТЬ у самой двери = `возврат SetOpen − t` ({ДИЗ 0x62FFA0: `+24 = v9 - v8`});
    /// возврат = `max(длительность_детали × Δфазы) + t + 0.2` ({ДИЗ 0x426740..0x4267E8}, константа
    /// {ДАН 0x6833C0}; длительность детали — из дорожек `.mllev`, {ДАН}). Скрипт зовёт СЛОТ 4
    /// (`SetOpen`, `sub_426670`), не Toggle: состояние ставится ЯВНО (`фаза > 0.5`), дверь в нужном
    /// состоянии не инвертируется — едет ноль фазы и хвостовые `0.2` (`sub_426BD0` при `|target −
    /// phase| < 0.001` движение не заводит); неизвестное имя — `0.0` (акт кончается на первом
    /// `update`). Рёбра пишутся в ЗАПЕЧАТАННУЮ таблицу (`World::sealed_grid`,
    /// `SealedGrid::door_edges_mut`), на которой `start_move_to_cursor` строит
    /// [`crate::logic::path::PassField`] («hex N is unreachable»); клик
    /// (`Self::apply_object_use`) и взрыв (`Self::blow_doors_open`) пишут туда же — запись в
    /// сырую `World::grid` ничего не меняла (`sub_4370A0` у оригинала пишет в единственную
    /// таблицу, у порта их две). Успех поднимает `GridOverlay::dirty`. Память кампании
    /// ([`crate::logic::door_memory`]) скриптовая дверь НЕ наполняет: дерево 1 `levels.dat` пишет
    /// только `sub_57A960` (единственный вызывающий — клик-употребление `sub_56FE80`), иначе
    /// катсценная дверь ожила бы уже ОТКРЫТОЙ при повторном входе (дверь бара).
    fn door(&mut self, name: &str, open: bool) -> f32 {
        let key = name.to_ascii_lowercase();
        let Some(grid) = self
            .world
            .sealed_grid
            .as_mut()
            .map(crate::logic::hex::SealedGrid::door_edges_mut)
        else {
            eprintln!(
                "kdrport level {}: {name}: no grid, no doors",
                self.level.name
            );
            return 0.0;
        };
        let now = self.world.clock_seconds;
        let Some(seconds) = self.objects.doors.set_open(&key, grid, open, now) else {
            eprintln!(
                "kdrport level {}: {}({name}) -- no such door on this map",
                self.level.name,
                if open { "open" } else { "close" }
            );
            return 0.0;
        };
        self.overlay.invalidate();
        // Доремастер 1.8: дверь, открытую сценой, `game.exe` запоминает, как кликнутую
        // (`sub_5B1690` вставляет имя в `dword_6CDD88`); у kdgame — нет (док выше).
        if open {
            crate::logic::door_memory::record_scripted_open(&key);
        }
        eprintln!(
            "kdrport level {}: {}({name}) -- {} ({seconds:.3}s, sub_4367F0)",
            self.level.name,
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
        // YOLO «не ждать скриптовых дверей» ({ОТСТ решение владельца}): вне катсцены акт кончается на первом `update`, створка едет сама (её ведут часы двери, не акт), рёбра уже переписаны. У оригинала `DoorAct` держит очередь на весь клип, а с ней и ввод игрока ([`Self::game_form_held_by_script`]). В катсцене ждём, как оригинал: следующий акт сцены может рассчитывать на открытый проём.
        if yolo_on(crate::core::config::YOLO_SCRIPT_DOORS_NO_WAIT_KEY)
            && !self.ui.scene_mode.is_active()
        {
            return 0.0;
        }
        seconds
    }

    /// Делитель `exp(N)` — см. `GameScene::experience_recipients`.
    fn squad_size(&self) -> usize {
        self.experience_recipients().len()
    }

    /// ≙ цикл раздачи `sub_526A20` плюс `sub_514190`: по числу на бойца в порядке отряда, в живой пул и через половину повышения уровня `sub_514190` ([`crate::logic::experience::Experience::give`]).
    /// Деление — [`crate::logic::pol::act_world::split_experience`] (с арифметикой оригинала, включая знаковую ошибку). Тело без пула опыта (машина, торговец) получателем быть не может: фильтр держится [`Section::People`].
    fn grant_experience(&mut self, per_member: &[i32]) {
        let recipients = self.experience_recipients();
        let thresholds = self.level.level_thresholds.clone();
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
            self.play_levelup_if_raised(index, raised);
        }
        eprintln!(
            "kdrport level {}: exp -- {:?} handed to {} fighter(s)",
            self.level.name,
            per_member,
            recipients.len().min(per_member.len())
        );
    }

    /// ≙ `PoL::GiveItemsAct` `0x6331D0` → `sub_5C6E70`: разрешить имя и применить найденную запись
    /// к вещам цели (`sub_53C890`). {ДИЗ 0x5C6E70} У имени ровно ОДИН читатель —
    /// `Scripts/Logic/item_sets.txt`: акт зовёт `sub_537C60(name, out, &index)`, имя файла —
    /// `off_7040DC` = `"scripts/logic/item_sets.txt"`; сравнивается ТОЧНО ПЕРВАЯ колонка
    /// (`char_traits<char>::compare`), копируется вторая. Другое имя файла — SEH catch-функлет
    /// (0x537E09, `push off_7040E0` = `"scripts/spawn/item_sets.txt"`, resume 0x537CF1) — файла в
    /// поставке нет. Таблицы предметов (weapons/ammunition/armors/equipment/grenades) не
    /// открываются: `give(standart_medikit)` работает, потому что ЭТО ИМЯ ТОЖЕ НАБОР
    /// (`item_sets.txt:121`).
    /// Промах — `parseThingScript: нет набора предметов <name> в item_set.xls` (`unk_698334`):
    /// оригинал ничего не даёт; набор с неразобранным СОДЕРЖИМЫМ — `ошибочный набор предметов` +
    /// строка + позиция (`unk_698360`, `unk_698390`, `unk_6983A8`), тоже тихо; порт хранит оба
    /// класса (`ItemSets` держит неразобранные строки диагностикой, [`ItemSets::get`] их не
    /// находит). Содержимое — скрипт вещей (`sub_53C890`: tolower, по вызову фабрики на предмет —
    /// слоты `UsualThingFactory`, vtable ThingsGiver 0x69AAB4): порт гонит строку через
    /// [`crate::logic::inventory::instantiate`], вещи — в [`crate::logic::death::Group::Backpack`],
    /// `money(N)` — в кошелёк отряда (СЧЁТЧИК, не предмет; тот же путь
    /// [`Self::debug_give_set_to`]).
    /// {ДИЗ 0x53C890 case 11 → 0x53D3F0} `info(...)` не создаёт предмета, но не пуст: токен 11
    /// лексера ({ДИЗ 0x5385D0}) → `sub_53D3F0` с `v9 = nullptr`. В `sub_53D3F0` ВТОРОЙ токен — ВИД
    /// инфо (`organization`=15, `human`/`trader`/`vehicle`=12..14, вещи 0..10; 1/11 — ParseError);
    /// таблица переходов (`0x53D664`): 0..10 — слот 4 акцептора, 12..14 — слот 3, 15 — слот 2.
    /// `info(organization, X)`: case 15 (0x53D61D) копирует `X` и зовёт слот 2 = `sub_632830`, при
    /// цели-бойце (`sub_516670(target) == 4`) пишет `{X, flag=1}` в ГЛОБАЛЬНЫЙ реестр знаний
    /// `dword_70F5C4` (`sub_5155F0` + `sub_56E5C0`; читатели вроде `sub_590DB0` сбрасывают флаг).
    /// Так `give(database_00)` (награда Тролля, `__sys.act:234`, пять `info(organization,*)`)
    /// предмета не даёт, но взводит пять записей; счётчики отчёта (`sub_624500`/`sub_624520`) сидят
    /// в форвардерах ФАБРИКИ — видимая награда `exp(100)`. ОТСТУПЛЕНИЕ: порт реестр не моделирует и
    /// пропускает `info`. ⚠️ Какой КАРМАН заполняет оригинал, не установлено (`sub_53C890` не
    /// дизассемблирована до имени кармана); порт — [`crate::logic::death::Group::Backpack`],
    /// единственный неограниченный: выбор порта.
    fn give(&mut self, item: &str, to: Option<&str>) {
        let target = match to {
            Some(name) => self.body_by_sys_name(name),
            None => self.player_body(),
        };
        let Some(index) = target else {
            eprintln!(
                "kdrport level {}: give({item}{}) -- no such body on this map",
                self.level.name,
                to.map_or_else(String::new, |name| format!(",{name}"))
            );
            return;
        };
        // {ДАН} Резолвер читает item_sets.txt (сверено по kdgame.exe): 62 из 90 различных имён `give(...)` поставочных актов — имена наборов, а НИ ОДНО из остальных 28 (мёртвые данные: `ann_letter`, `order_1`, `database_security`, …)
        // не несёт и ни одна из пяти таблиц предметов, так что откат на таблицу не сработал бы там, где оригинал молчит.
        let Some(set) = self.level.item_sets.get(item) else {
            let broken = self
                .level
                .item_sets
                .diagnostics()
                .iter()
                .any(|d| d.name == item);
            if broken {
                eprintln!(
                    "kdrport level {}: give({item}) -- parseThingScript: ошибочный набор предметов \
                     <{item}> в item_sets.txt; nothing given",
                    self.level.name
                );
            } else {
                eprintln!(
                    "kdrport level {}: give({item}) -- parseThingScript: нет набора предметов <{item}> \
                     в item_sets.txt; nothing given",
                    self.level.name
                );
            }
            return;
        };
        let script = set.script.clone();
        let instantiated = crate::logic::inventory::instantiate(&script, &self.level.item_tables);
        let mut things = Vec::with_capacity(instantiated.items.len());
        let mut money = 0i32;
        for instance in &instantiated.items {
            match instance {
                // info(...) кладёт запись в РЕЕСТР ЗНАНИЙ, не в инвентарь ≙ акцепторы ThingsGiver `sub_632800/632830/632A20`: вид записи выбирает архив и маску ({ДИЗ 0x53D3F0, таблица 0x53D664});
                // `sub_516670(this[2]) == 4` («цель — боец») выполнено самим фактом найденного тела (`body_by_sys_name`/`player_body` отвечают только бойцами).
                // Дубль гасит сам архив (`sub_56E5C0`): счётчик изменений двигается на настоящем добавлении, «В журнал добавлена запись» молчит на повторе, как у оригинала.
                crate::logic::inventory::ItemInstance::Info { category, key } => {
                    let (side, mask) = crate::logic::handbook::info_slot(*category);
                    if self.database.handbook.add_info(side, key, mask) {
                        self.database.stamp += 1;
                        eprintln!(
                            "kdrport level {}: give({item}) -- handbook + {key} ({side:?})",
                            self.level.name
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
            let before = self.trade.purse.amount();
            self.trade.purse.set(before.saturating_add(money));
            eprintln!(
                "kdrport level {}: give({item}) -- purse {before} -> {}",
                self.level.name,
                self.trade.purse.amount()
            );
        }
        let level = self.level.name.clone();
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
                    "kdrport level {}: give({item}) -> {owner}, backpack slot {slot}",
                    level
                ),
                Err(_) => eprintln!(
                    "kdrport level {}: give({item}) -> {owner}: the backpack refused it",
                    level
                ),
            }
        }
    }

    /// ≙ `PoL::GiveMoneyAct` `0x631A90` → `sub_52C360(n)`: `n` ПРИБАВЛЯЕТСЯ к единому кошельку отряда (`dword_70FBAC`, [`crate::logic::trade::Purse`]) — поэтому отрицательный аргумент допустим (`money(-50)` в поставочных файлах).
    /// `{ДАН}` ноль вызовов в 19 живых `.act`; слово встречается 19 раз по каталогу — файл, ставший живым, найдёт глагол рабочим.
    fn give_money(&mut self, amount: i32) {
        let before = self.trade.purse.amount();
        self.trade.purse.set(before.saturating_add(amount));
        eprintln!(
            "kdrport level {}: money({amount}) -- purse {before} -> {}",
            self.level.name,
            self.trade.purse.amount()
        );
    }

    /// ≙ `PoL::AlignmentAct` `0x631CD0`: писатель менеджера фракций `sub_577D30` ДВАЖДЫ,
    /// `(A,B,rel)` и `(B,A,rel)` (симметрия —
    /// [`Alignment::set_relation`](alignment::Alignment::set_relation)). Обе записи обязательны:
    /// живая таблица уровня отвечает ИИ каждый кадр, а запись
    /// [`Campaign::push_alignment`](crate::logic::campaign::Campaign::push_alignment) переживает
    /// карту (менеджер `sub_576080()` глобален; порт перепарсивает `alignment.txt` на загрузке и
    /// воспроизводит журнал, `GameScene::replay_alignment_overrides`). Лента (слушатель
    /// `sub_510CB0`): каждый односторонний вызов, ГДЕ ОТНОШЕНИЕ СМЕНИЛОСЬ, печатает «{display A} -
    /// {display B} - {слово}»; no-op гасит гейт ({ДИЗ 0x577DFD}) выше рассылки, направление с
    /// «player» первым гасит слушатель ({ПСК 0x510CB0}) — с игроком одна строка, без — две.
    /// Направление снимается ДО записи тем же читателем
    /// ([`alignment::Alignment::writer_relation`]). Хвост ({ПСК 0x577D30: `sub_50F660(0, 9, 0)`}) —
    /// [`observers::ManagerEvent::FORCE_RELATION_CHANGED`]. ОТСТУПЛЕНИЕ: у оригинала на направление
    /// свой конвейер «печать → 0x23 → событие 9», порт печатает оба, потом рассылает 0x23; следа
    /// нет (подписчиков нет).
    fn set_alignment(&mut self, a: &str, b: &str, relation: alignment::Relation) {
        // Снято ДО записи тем же читателем, каким гейтится писатель ({ДИЗ 0x577DFD}): no-op-направление ничего не печатает и события 9 не шлёт.
        let changed_ab = self.world.alignment.writer_relation(a, b) != relation;
        let changed_ba = self.world.alignment.writer_relation(b, a) != relation;
        self.world.alignment.set_relation(a, b, relation);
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
            "kdrport level {}: alignment({a},{b},{relation:?})",
            self.level.name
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
            "kdrport level {}: roster {sys_id} {} (changed={changed})",
            self.level.name,
            if allowed { "allowed" } else { "struck out" }
        );
    }

    /// ≙ `sub_5C62E0` — вступление в отряд ЧЕРЕЗ проверку ростера. `{ПСК}` порядок:
    /// `sub_5CA0A0(name)` («есть ли имя в ростере допущенных»), `sub_516670(e) == 4` («человек»),
    /// `sub_5C6800(player, e)`: `add_hero(X)` для имени вне ростера молча ничего не делает —
    /// воспроизведено. Присоединён у порта = ТЕАМА тела `team == `[`squad::PLAYER_TEAM`] (как
    /// `GameScene::hack_body`). ⚠️ Новый член приходит БЕЗ `items`:
    /// [`crate::logic::squad::SquadMember::items`] — колонки спавн-таблицы, из которых тело
    /// ПЕРЕСТРАИВАЕТСЯ на следующей карте; снаряжение — [`PopulationPlacement::inventory`]; на этом
    /// уровне всё остаётся в руках, на следующем переоснащается из `people.txt`. ОТСТУПЛЕНИЕ: у
    /// оригинала путешествует сама сущность.
    fn squad_add(&mut self, sys_id: &str) -> bool {
        if !squad::roster::peek(|roster| roster.allows(sys_id)) {
            eprintln!(
                "kdrport level {}: add_hero({sys_id}) -- not in the roster; nothing happens",
                self.level.name
            );
            return false;
        }
        let Some(index) = self.body_by_sys_name(sys_id) else {
            eprintln!(
                "kdrport level {}: add_hero({sys_id}) -- no such body on this map",
                self.level.name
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
        if let Some(refusal) = self.join_refusal(sys_id, candidate_rank, candidate_cannot_dismiss) {
            let shown = self.shown_body_name(index);
            let line = str_res::format1(self.level.strings.get(refusal), &shown);
            self.post_message(line);
            eprintln!(
                "kdrport level {}: add_hero({sys_id}) -- refused, {refusal}",
                self.level.name
            );
            return false;
        }
        let Some(placement) = self.try_body_mut(index) else {
            return false;
        };
        // Имя подкоманды сюда НЕ пишется: вступление (`sub_5C6780 → sub_5287F0(e,4)`) контекст подкоманды УНИЧТОЖАЕТ (`{ДИЗ 0x528979} sub_51F9E0(e,0)`), а ключ стороны `4` во враждебности — литерал `"player"` со стека `sub_5767A0`, не подкоманда.
        let member = crate::logic::squad::SquadMember {
            person: placement.sys_name.clone(),
            label: String::new(),
            items: Vec::new(),
            gait: placement.gait,
            stance: placement.stance,
            // Боец связывается со СВОИМ телом номером сразу: тело уже на карте, вербовка его не создаёт, а переписывает младший байт слова живой записи (`sub_5287F0`) — номер известен и не изменится.
            body: Some(index),
        };
        // Сторона правится ОДНОЙ дверью — строка тела и младший байт слова записи ([`GameScene::recruit_into_player_squad`], адреса `sub_5287F0` там). Заходит через `sub_5C6780`,
        // который ДО смены стороны спрашивает, был ли отряд пуст, и пустому отряду выделяет новичка ([`GameScene::admit_into_player_squad`]).
        self.admit_into_player_squad(index);
        self.world.squad.members.push(member);
        // ⛔ Портреты грузятся ОДИН РАЗ, на загрузке (`load_portraits`), и только для тел уже в
        // команде игрока: вступивший скриптом боец не попадал ни в один список ресурсов («у Джоба в
        // HUD нет аватарки»). `{ДАН}` тройка `Job.tga` / `Job_gray.tga` / `Job_dead.tga` в поставке
        // есть. Три состояния портрета нового бойца; тот же путь кормит панель, экран героя и
        // торговли (`hud::portrait_path`).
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
        // {ДАН} Единственный ТЕКСТ события — уведомление `aiu_join` «`%s` в команде.». Субтитров у реплик нет: в `sounds.txt` только имена `.wav`. Имя ОТОБРАЖАЕМОЕ, как в вопросе о вербовке.
        let shown = self
            .try_body(index)
            .map(|placement| placement.display_name.clone())
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| sys_id.to_owned());
        let line = str_res::format1(self.level.strings.get("aiu_join"), &shown);
        self.post_message(line);
        // «Помощник»: герой добавлен в отряд (событие 3 спавнера, `NewHeroHelper`).
        crate::logic::helper::event(&crate::logic::helper::HelperEvent::HeroJoined);
        self.widen_exits_for_party();
        eprintln!(
            "kdrport level {}: add_hero({sys_id}) -- joined, squad is now {}",
            self.level.name,
            self.world.squad.len()
        );
        true
    }

    /// ≙ `sub_5C71E0(msg)` внутри `sub_5C62E0`: показать «Взять %s в команду?» и не возвращаться, пока игрок не ответил; порт возвращается сразу, ждёт акт.
    /// `{ДАН}` подпись — ключ `gqs_add_hero` из `Scripts/Logic/str_res.txt`; `%s` подставляется `replacen` (шаблон из данных `format!` не принимает).
    /// `false` — спросить не на чем (нет файла экрана): акт вступает без вопроса; у оригинала то же при `+108 == 0` (ветка `||` коротит до вступления).
    fn recruit_ask(&mut self, sys_id: &str) -> RecruitAsk {
        if self.questions.recruit.is_some() {
            return RecruitAsk::Asked;
        }
        // {ДИЗ} `sub_5C62E0` (kdgame и polmis побайтно): проверки идут ДО окна — ростер
        // (`0x5C634E`), уже в команде 4 (`0x5C635E cmp eax,4`), место и звание (`0x5C6371`,
        // `0x5C6383`); любая неудача — `je 0x5C648C`, возврат 0 без вопроса. Затем
        // `0x5C644A mov al,[eax+0x6c]` / `je 0x5C646A`: байт `+108` нулевой (`cannot_dismiss`) —
        // вступление `sub_5C6780` без окна. {ДАН} ВЗ: стартовый `add_player` =
        // `camfocus(player)&add_hero(player)`, у `player` `cannot_dismiss = yes`.
        if let Some(placement) = self
            .body_by_sys_name(sys_id)
            .and_then(|index| self.try_body(index))
        {
            let refused = !squad::roster::peek(|roster| roster.allows(sys_id))
                || placement.section != Section::People
                || placement.team == squad::PLAYER_TEAM
                || self
                    .join_refusal(sys_id, placement.rank, placement.cannot_dismiss)
                    .is_some();
            if refused || placement.cannot_dismiss {
                eprintln!(
                    "kdrport level {}: add_hero({sys_id}) -- без вопроса ({})",
                    self.level.name,
                    if refused {
                        "проверки не пройдены"
                    } else {
                        "cannot_dismiss: +108 == 0"
                    }
                );
                return RecruitAsk::JoinNow;
            }
        } else {
            // Тела нет — `sub_5C6A50` пуст, `sub_5C62E0` кончается на `0x5C631C` без окна.
            return RecruitAsk::JoinNow;
        }
        let (width, height) = self.ui_canvas_i32();
        // `%s` — имя ОТОБРАЖАЕМОЕ, не `sys_id`: `{ПСК}` `sub_5C62E0` берёт его через `sub_52B5B0(HumanInfo)`, как подпись говорящего в окне реплики; у порта снято на размещении ([`PopulationPlacement::display_name`]).
        // Пусто — откат на `sys_id`.
        let shown = self
            .body_by_sys_name(sys_id)
            .and_then(|index| self.try_body(index))
            .map(|placement| placement.display_name.clone())
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| sys_id.to_owned());
        let sentence = self
            .level
            .strings
            .get(RECRUIT_QUESTION_KEY)
            .replacen("%s", &shown, 1);
        let Some(question) = crate::shell::question_box::QuestionBox::ask(
            &self.level.assets,
            &self.level.strings,
            sentence,
            (width, height),
        ) else {
            eprintln!(
                "kdrport level {}: add_hero({sys_id}) -- нечем спросить, беру без вопроса",
                self.level.name
            );
            return RecruitAsk::NoWindow;
        };
        let assets = question.assets();
        let (pictures, fonts) = (assets.pictures, assets.fonts);
        for picture in &pictures {
            self.ensure_picture(picture);
        }
        for face in &fonts {
            self.ensure_font(face);
        }
        self.questions.recruit = Some(RecruitQuestion {
            question,
            sys_id: sys_id.to_owned(),
            answer: None,
            offer: false,
        });
        RecruitAsk::Asked
    }

    /// Ответ, если дан; забрав его, окно убирается (следующий `add_hero` спросит заново).
    fn recruit_answer(&mut self) -> Option<bool> {
        let answer = self.questions.recruit.as_ref()?.answer?;
        self.questions.recruit = None;
        Some(answer)
    }

    /// ≙ скан Finder-акта bring-задачи (`sub_629260`/`sub_629330`): несёт ли сторона игрока ПРЕДМЕТ
    /// НАБОРА `item` (набор `Scripts/Logic/item_sets.txt`, разрешается `sub_5C6E70`; значение —
    /// вещевым парсером, КАЖДЫЙ вызов дёргает слот приёмника): `money(N)` сверяет сумму с кошельком
    /// (`sub_628CB0`, `setle`), вещь — скан семи разрядов по (класс, имя) (`sub_628D50` →
    /// `sub_628E90`, точное `char_traits::compare`). Вопрос «Вы желаете отдать предметы?» гейтится
    /// флагом скана (`[ДИЗ 0x6293e8: cmp [var_1D8],0 … jz]`; `v11` — флаг Finder-акта). `false` —
    /// имени в `item_sets.txt` нет (`sub_537C60` промах) или не несёт/недоплачивает. Скан — по
    /// ПЕРЕНОСИМЫМ слотам ([`Inventory::iter_items_outside`](crate::logic::death::Inventory::iter_items_outside)): установленный имплант (группа 6)
    /// предметом набора не считается ([`crate::logic::bring`]).
    fn squad_carries(&self, item: &str) -> bool {
        let Some(checks) = crate::logic::bring::resolve_set_checks(&self.level.item_sets, item)
        else {
            eprintln!(
                "kdrport level {}: bring {item} -- имени нет в item_sets.txt, скан не состоялся",
                self.level.name
            );
            return false;
        };
        crate::logic::bring::finder_ok(&checks, self.trade.purse.amount(), |wanted| {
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
    /// `money(N)` вычитает из кошелька — изъятие ЧАСТИЧНОЕ (`sub_628CE0: sub_52BCE0() - N → sub_52F9E0`; выключатель денег гейтит только запись, [`Purse::set`](crate::logic::trade::Purse::set)).
    fn take_from_squad(&mut self, item: &str) -> bool {
        let Some(checks) = crate::logic::bring::resolve_set_checks(&self.level.item_sets, item)
        else {
            return false;
        };
        let mut took_any = false;
        for check in checks {
            match check {
                crate::logic::bring::CarryCheck::Money(amount) => {
                    // Знаковое вычитание, как у оригинала (`sub eax, [arg]`): уход в минус кошельку не мешает — Finder при нехватке вопроса не даёт.
                    let before = self.trade.purse.amount();
                    self.trade.purse.set(before.wrapping_sub(amount));
                    took_any = true;
                }
                crate::logic::bring::CarryCheck::Thing(wanted) => {
                    took_any |= self.take_thing_from_squad(&wanted);
                }
            }
        }
        took_any
    }

    /// ≙ `sub_550A90(sub_5230E0("qqs_want_give_item"))` внутри `sub_629330`: «Вы желаете отдать предметы?», `{ДАН} str_res.txt:195`. Форма `Self::recruit_ask` без `%s`: ключ один, что бы игрок ни нёс.
    fn bring_ask(&mut self, item: &str, who: &str) -> bool {
        if self.questions.bring.is_some() {
            return true;
        }
        let (width, height) = self.ui_canvas_i32();
        let Some(question) = crate::shell::question_box::QuestionBox::open(
            &self.level.assets,
            &self.level.strings,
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
            "kdrport level {}: bring {item} -> {who}: «{}»",
            self.level.name,
            self.level.strings.get(BRING_QUESTION_KEY)
        );
        self.questions.bring = Some(BringQuestion {
            question,
            item: item.to_owned(),
            who: who.to_owned(),
            answer: None,
        });
        true
    }

    /// Ответ, если дан; забрав его, окно убирается (следующая выдача спросит заново).
    fn bring_answer(&mut self) -> Option<bool> {
        let answer = self.questions.bring.as_ref()?.answer?;
        self.questions.bring = None;
        Some(answer)
    }

    /// ≙ `sub_5230E0`: ключ → собственная таблица строк уровня (`str_res.txt`), промах — пустая строка (как у оригинала). Читает репортёр наград для «Команда получила: …».
    fn str_res(&self, key: &str) -> String {
        self.level.strings.get(key).to_owned()
    }

    /// ≙ `sub_56E350(строка, 0)`: строка в ленту справа. Репортёр наград зовёт её в кадр завершения хук-акта квеста — синхронно с тиком, как dispose записи отчёта у оригинала (`0x624440` → `0x624080` → `0x56E350`): прямой вызов мира, не опрос.
    fn post_feed_line(&mut self, line: &str) {
        self.post_message(line);
    }

    /// ≙ `PoL::AddRankAct` `0x630C60`: [`GameScene::promote_rank`].
    fn add_rank(&mut self, name: &str) -> Option<i32> {
        self.promote_rank(name)
    }

    /// ≙ `sub_5C71A0` — увольнение из отряда; правит СЛОВО ЖИВОЙ ЗАПИСИ. `{ДИЗ 0x5C71A0..0x5C71CA}`
    /// вся функция, обе половины перенесены буквально:
    /// ```text
    /// 0x5c71ad  call 0x516670          ; младший байт слова записи
    /// 0x5c71b2  cmp  eax, 4            ; ...ровно 4 -- иначе выйти, ничего не делая
    /// 0x5c71b5  jne  0x5c71cf
    /// 0x5c71bb  call [eax + 0x14]      ; слот 5 сущности
    /// 0x5c71bf  mov  [ebp + 0xc], 8    ; ВТОРОЙ АРГУМЕНТ = 8
    /// 0x5c71ca  jmp  0x5287f0          ; хвостовой переход в смену стороны
    /// ```
    /// `sub_5287F0` кончается перезаписью младшего байта (`{ДИЗ 0x528A3E call 0x516670}` старый,
    /// `{ДИЗ 0x528A46 call 0x515A30}` `and [ecx+8], ~байт`, `{ДИЗ 0x528A50 call 0x518F80}` `or
    /// [ecx+8], байт`); второй писатель перехода — `sub_589E10` («уволить героя», `{ДИЗ 0x589F93:
    /// push 8; 0x589F96: call 0x5287F0}`). ⇒ увольнение = `4 → 8` ([`registry::TEAM_CIVILIAN`]) той
    /// же дверью, что приём (`Self::recruit_into_player_squad`): иначе обход `walk(вид, 0x04,
    /// где)` выдавал бы уволенного за бойца, а снос на заходе `sub_50B960(0x700, 0xFFFFFFFB,
    /// 0x3B0000)` возил бы за игроком. ОТСТУПЛЕНИЕ: оригинал отцепляет сущность от player-ОБЪЕКТА,
    /// у порта строка команды: уход — обратное `Self::squad_add`, команда пуста
    /// ([`turn::side_of_team`] → `None`, пустая `subteam` — ничей враг,
    /// [`PopulationPlacement::subteam`]). Какую сторону оригинал оставляет телу и как бит `0x08`
    /// соответствует строке `alignment.txt` — не установлено (сам бит доказан).
    /// ⛔ Ворот `if_can_dismiss` на ЭТОМ пути нет, заводить их — выдумка: `{ПСК 0x589E10}`
    /// `if_can_dismiss` — КЛЮЧ СТРОКИ (`sub_5230E0(врем, "if_can_dismiss")`, как `sub_5C64B0`
    /// достаёт `gqs_can_not_add_hero`, `sub_492000`, окно да/нет `sub_550A90`; `{ДАН}`
    /// `Scripts/Logic/str_res.txt:111` «Вы действительно хотите уволить %s?») — вопрос в экране
    /// героя; байт `+108` читает не `sub_589E10`, а `sub_589B10`, ПОСЛЕ увольнения (`[ПСК
    /// 0x589B10]` `sub_46D2B0(экран, 0, гейт && *(описание+108) != 0)` — КНОПКА); метод — порт
    /// `sub_5C71A0`, скриптовой дороги (вызывающий `{ПСК 0x5D11E0}` `PoL::HeroAct`:
    /// `sub_5C6A50(имя)` → `sub_5C71A0(сущность)` без `+108`; `sub_5C71A0` целиком — `cmp eax, 4` и
    /// `jmp 0x5287F0`), `cannot_dismiss` здесь отказал бы там, где оригинал исполняет. `+108`
    /// читается в подсчёте мест (`Self::join_refusal`). Метод — только половина сущности,
    /// `sub_5C71A0`; половина ростера `remove_hero` — в акте ([`crate::logic::pol::act_entity`]):
    /// уменьшает счётчик `add_hero` (`{ДИЗ}` `0x5D1234 cmp byte ptr [esi + 9], al` → `0x5D1242 call
    /// 0x5CA730`).
    fn squad_remove(&mut self, sys_id: &str) -> bool {
        self.squad_leave(sys_id, false)
    }

    /// Вторая половина `enable_level`/`disable_level`: ≙ `sub_534040(dword_70FC4C, …)` в `sub_549CF0`, перезаписывает битовую маску активных зон выхода ТЕКУЩЕЙ карты.
    /// ОТСТУПЛЕНИЕ: маски у порта нет — оригинал кэширует слово на объекте мира (читает слот 9, `sub_5498A0`), порт каждый раз ВЫВОДИТ её из `.grid`, на котором стоит отряд (`Self::party_joint_masks`): инвалидировать нечего, следующий вопрос видит новый ответ.
    /// Метод пересчитывает и СООБЩАЕТ: строка в терминале — способ владельцу увидеть закрытый шлюз `_monorail.act`. Пересчёт через `Self::open_exit_slots`, как у `Self::party_exit`: расхождение «объявлено» и «где можно пройти» невозможно.
    fn refresh_exit_mask(&mut self) {
        let open = self.open_exit_slots();
        // Слой `joint` собран по прежней маске: сбросить кэш слоёв, чтобы следующий кадр показал новые зоны (`sub_549CF0` → `sub_526E50`).
        self.overlay.cache = None;
        self.overlay.invalidate();
        eprintln!(
            "kdrport level {}: exit zones now open: {open:?}",
            self.level.name
        );
    }

    /// ≙ `sub_523B10` — отдать назначение менеджеру экранов и вернуться; уровень НЕ грузит, и этот тоже.
    /// Контракт §6: имя паркуется в `ShellState::pending_level_change`, смена — в конце [`GpuScene::tick`]. ⛔ Здесь нельзя: вызов внутри `GameScene::pump_campaign`, тика очереди актов, а сцена не заменит себя, пока очередь на ней идёт.
    fn request_level(&mut self, destination: &str) {
        eprintln!(
            "kdrport level {}: level({destination}) -- level change requested",
            self.level.name
        );
        self.shell.pending_level_change = Some(destination.to_owned());
    }

    /// ≙ `sub_46AF10` → `sub_46BCE0` — имя ролика без пути и расширения отдаётся плеер-листу; плеер
    /// КРУТИТСЯ ЗДЕСЬ (вложенный цикл оригинала). У порта цикла нет: плеер поднимается оверлеем
    /// `ShellState::movie`, акт ([`crate::logic::pol::world::ScriptWorld::movie_playing`]) и тик ждут
    /// конца. Плёнка — [`FilmScene`] (`crate::data::clip::ClipSource` по самому `.bik` + его звуковая
    /// дорожка); тема уровня срезана (`stop_theme` +
    /// [`MusicDirector::film_cut_theme`](crate::logic::music::MusicDirector::film_cut_theme)), возвращается `Self::resume_level_theme`; пометка
    /// просмотренности — ДО открытия, как верхний цикл `sub_46BCE0`
    /// ([`crate::logic::movies::mark_watched`]); неоткрываемый ролик — ВИДИМАЯ ошибка
    /// (`Self::gpu_error`). ⛔ Поднятие не меняет сцену (идёт внутри тика очереди актов) и не
    /// пересобирает уровень: плёнка замораживает.
    fn play_movie(&mut self, name: &str) {
        // `-nofilms`: сюжетный ролик пропущен, очередь актов идёт дальше, как после доигранной плёнки.
        if crate::logic::movies::skip_story_films() {
            eprintln!(
                "kdrport level {}: movie({name}) пропущен (-nofilms)",
                self.level.name
            );
            return;
        }
        if let Err(error) = self.raise_story_film(name) {
            // Ошибка декодирования/отсутствия файла — ВИДИМАЯ: диагностический экран следующего кадра, а не «плёнка кончилась, играем дальше».
            eprintln!("kdrport level {}: {error}", self.level.name);
            self.world.gpu_error = Some(format!("movie {name}: {name}.bik не открылся"));
            return;
        }
        eprintln!(
            "kdrport level {}: movie({name}) -- the film is up; the act queue holds",
            self.level.name
        );
    }

    /// Вопрос акта «плёнка ещё идёт?» — порт вложенного цикла `sub_46BCE0`. `ShellState::movie` снимает сам тик кадра, когда плёнка доиграла или пропущена (Space/Esc; мышь цикл оригинала не читает; политика — внутри [`FilmScene`]).
    fn movie_playing(&self) -> bool {
        self.shell.movie.is_some()
    }

    /// ≙ `WinGameAct` / `LooseGameAct`: поднять флаг «игра кончена» (`*(sub_5C3960() + 18) = 1`) и
    /// уйти на экран победы (`off_6F28AC`) либо поднять окно поражения над главным экраном
    /// (`off_6F20F4`/`off_6F27E4`). Флаг — `ShellState::game_ended`; с этого кадра [`GpuScene::tick`]
    /// живёт веткой флага `sub_46B900` (`{ДИЗ 0x46bb21}`): только рендер и тик скриптовой очереди.
    /// Победа (`wingame`, `0x630BA0`): `{ПСК}` `sub_47B240(sub_403D20(), off_6F28AC)` = форма
    /// `CreditsMenu`, смена отложена в `ShellState::pending_menu` (до хвоста [`GpuScene::tick`]:
    /// сцена не заменит себя из тика очереди). Поражение (`loosegame`, `0x6332F0`): `{ПСК}`
    /// спрятать HUD (`off_6F20F4`/`off_6F27E4`), поднять окно опций в РЕЖИМЕ 2
    /// (`Screens::show(7)` + `setMode(2)`) — `Self::open_end_of_game_dialog`: панель `SaveLoad` в
    /// стратегии загрузки, «ok» грузит выбранный слот, «cancel» и `Esc` уводят в главное меню.
    fn end_game(&mut self, win: bool) {
        self.shell.game_ended = Some(win);
        // Телеметрия headless-прогона: конец игры — событие наравне со смертью и ходами.
        self.note_trace("game_over", None, None, format!("win={win}"));
        eprintln!(
            "kdrport level {}: {} -- the game is over ({})",
            self.level.name,
            if win { "wingame" } else { "loosegame" },
            if win {
                "credits next; deferred switch"
            } else {
                "mode-2 dialog up, level frozen"
            }
        );
        if win {
            self.shell.pending_menu = Some("CreditsMenu");
        } else {
            self.open_end_of_game_dialog();
        }
    }

    // Шесть глаголов ходьбы.

    /// ≙ `PoL::MovePersonAct::start` (`0x633810`) шаг в шаг; порядок отказов оригинала: 1.
    /// `sub_5C6A50(sys_id)` — обход по `entity->info->sysId` (⚠️ `sys_id`, не отображаемое имя;
    /// [`PopulationPlacement::sys_name`]); 2. [`MoveTarget::Zone`](crate::logic::pol::world::MoveTarget::Zone) — `sub_633720`
    /// ([`crate::logic::grid::Grid::named_cell`]), нет клетки — отказ; 3. `0 <= x < width && 0 <= y
    /// < height`; 4. тело уже на клетке — отказ (`sub_6336F0`); 5. `sub_55C2E0(entity, x, y,
    /// &path)`: пустой маршрут — ТИХИЙ отказ ([`crate::logic::path::PassField::path_to`]); 6. три
    /// параметра движения заменяются строкой `3 * gait`, старые сохраняются
    /// ([`MoveGait::parameters`](crate::logic::pol::world::MoveGait::parameters)); 7. `sub_5AD870(entity, path, 0x80020)` —
    /// `Self::start_move_along` с [`activity::MASK_MOVE_SCRIPT`]. Ходьбы ПЕР-ТЕЛЬНЫЕ: `|`-группа
    /// ({ДАН} `_helen.act:23`, до шести `runz`) идёт ПАРАЛЛЕЛЬНО; новый заказ телу с живой ходьбой
    /// заменяет её (слот 7 `sub_448EA0`).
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
                "kdrport level {}: script move: no entity with sys_id {sys_id:?}",
                self.level.name
            );
            return None;
        };
        let grid = self.world.grid.as_ref()?;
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
                        "kdrport level {}: script move: no cell on this map is labelled {name:?}",
                        self.level.name
                    );
                    return None;
                }
            },
            MoveTarget::Body(name) => {
                let Some((x, y)) = self
                    .script_approach_cell(body, name)
                    .or_else(|| self.script_target_cell(name))
                else {
                    eprintln!(
                        "kdrport level {}: script move: no body or death place named {name:?}",
                        self.level.name
                    );
                    return None;
                };
                (x, y)
            }
        };
        self.script_move_body(body, sys_id, x, y, gait)
    }

    /// `kdr_face(who, target)` — {ВЫВ ПОРТА}: поворот сразу, без активности поворота (у порта она
    /// одна на сцену, а телу шесть).
    fn script_face(&mut self, who: &str, target: &str) -> usize {
        let Some(target) = self.body_by_sys_name(target) else {
            return 0;
        };
        let turners: Vec<usize> = self
            .script_group(who)
            .into_iter()
            .filter(|&number| number != target)
            .collect();
        let mut turned = 0;
        for body in turners {
            if let Some(heading) = self.facing_from_body_to(body, target) {
                if let Some(placement) = self.try_body_mut(body) {
                    placement.facing_degrees = heading.to_degrees();
                    turned += 1;
                }
            }
        }
        eprintln!(
            "kdrport level {}: kdr_face({who}) -> {turned} body(ies) turned",
            self.level.name
        );
        turned
    }

    /// `kdr_vanish(who, heroes|traders)` — {ВЫВ ПОРТА}: имя в список убитых (как `sub_5B03E0` /
    /// `sub_5B0B80` `game.exe` 1.8 — сперва запись, потом снятие), затем [`Self::disappear`].
    fn script_vanish(&mut self, who: &str, trader: bool) -> usize {
        crate::logic::kills::with(|kills| {
            if trader {
                kills.dead_traders.record_death(who);
            } else {
                kills.dead_heroes.record_death(who);
            }
        });
        eprintln!(
            "kdrport level {}: kdr_vanish({who}) -- в списке убитых {}, расстановка его больше не ставит",
            self.level.name,
            if trader { "торговцев" } else { "героев" }
        );
        self.disappear(who)
    }

    /// `kdr_place(who, x, y)` ≙ размещение `Episode3::Scene2` `game.exe` (`sub_5B92F0`): кандидат
    /// `i` = `(x + i / 5, y + i % 5)` `{ДИЗ 0x5B9470..0x5B949F}` (там `x = [0x64D288] = 54`,
    /// `y = [0x64D28C] = 34`), в пределах карты и пустой (`IsEmptyFunctor`) — тело ставится
    /// (`sub_5AEC30`), счётчик `i` общий на все тела и не сбрасывается; `i == 40` — конец.
    fn script_place(&mut self, who: &str, x: i32, y: i32) -> usize {
        let bodies = self.script_group(who);
        let mut i = 0_i32;
        let mut placed = 0;
        for body in bodies {
            while i < 40 {
                let (cx, cy) = (x + i / 5, y + i % 5);
                i += 1;
                let (Ok(ux), Ok(uy)) = (usize::try_from(cx), usize::try_from(cy)) else {
                    continue;
                };
                let Some(hex) = self.world.grid.as_ref().and_then(|grid| grid.index(ux, uy)) else {
                    continue;
                };
                if self
                    .occupancy_by_hex()
                    .get(hex)
                    .copied()
                    .flatten()
                    .is_some()
                {
                    continue;
                }
                self.place_body_on_hex(body, hex);
                placed += 1;
                break;
            }
        }
        eprintln!(
            "kdrport level {}: kdr_place({who},{x},{y}) -> {placed} body(ies) placed",
            self.level.name
        );
        placed
    }

    /// `kdr_surround(who, target)` ≙ `Episode2::Scene2` `game.exe` `sub_5B83A0`: шесть клеток от
    /// клетки цели `{ДИЗ 0x5B7AA8..0x5B7CD3}` — `(0,+1) (+2,0) (+1,+2) (−1,−1) (−2,−1) (−1,+1)`, тело
    /// `i` идёт к клетке `i` ШАГОМ (`sub_5AECF0`, режим 2), если клетка в карте и до неё есть путь
    /// (`sub_5AF790`), иначе стоит.
    fn script_surround(
        &mut self,
        who: &str,
        target: &str,
    ) -> Vec<crate::logic::pol::world::ScriptMove> {
        const AROUND: [(i32, i32); 6] = [(0, 1), (2, 0), (1, 2), (-1, -1), (-2, -1), (-1, 1)];
        let Some((tx, ty)) = self
            .body_by_sys_name(target)
            .and_then(|body| self.route_xy_of_hex(self.body(body).hex))
        else {
            return Vec::new();
        };
        let walkers: Vec<usize> = self
            .script_group(who)
            .into_iter()
            .take(AROUND.len())
            .collect();
        let mut moves = Vec::new();
        for (body, (dx, dy)) in walkers.into_iter().zip(AROUND) {
            if let Some(handle) = self.script_move_body(
                body,
                who,
                tx + dx,
                ty + dy,
                crate::logic::pol::world::MoveGait::Walk,
            ) {
                moves.push(handle);
            }
        }
        moves
    }

    /// ≙ `activity->isRunning()` в `PoL::MovePersonAct::update` (`0x633AB0`). Пер-тельный слот `MovementState::active` стоит за актом `+64`: «идёт» = «у ЭТОГО тела есть живая ходьба».
    /// Замена ходьбы более новым заказом видна акту как «идёт» (акт ждёт НОВУЮ ходьбу; у оригинала старый акт по собственной цепочке `+64` увидел бы «не идёт»; на поставочных данных перекрывающих заказов одному телу нет).
    fn script_move_running(&self, body: usize) -> bool {
        // Ходьба ПЕР-ТЕЛЬНАЯ: «идёт» = «у тела есть живой слот»; заказы разных тел идут параллельно, как у оригинала.
        self.movement
            .active
            .iter()
            .any(|active| active.index == body)
    }

    /// ≙ половина восстановления `PoL::MovePersonAct::update` (`0x633AB0`): `sub_545F70`/`sub_545FC0`/`sub_5460C0` со своими сохранёнными `+52/+56/+60`, затем активность освобождается.
    fn script_move_finish(&mut self, handle: crate::logic::pol::world::ScriptMove) {
        self.script_restore_gait(handle);
        eprintln!(
            "kdrport level {}: script move of body #{} finished on hex {}",
            self.level.name,
            handle.body,
            self.try_body(handle.body)
                .map_or(usize::MAX, |placement| placement.hex)
        );
    }

    /// ≙ `sub_630F10`: настоящий выстрел `shooter → target` — тот же полный путь, что у игрока и ИИ (`Self::fire_between`, слот 7): камера выстрела, трассер, время полёта, урон, расход патронов.
    fn script_shoot(&mut self, shooter: &str, target: &str) -> bool {
        let (Some(from), Some(to)) = (
            self.body_by_sys_name(shooter),
            self.body_by_sys_name(target),
        ) else {
            eprintln!("kdrport pol: shoot {shooter} -> {target}: нет такой пары тел");
            return false;
        };
        self.fire_between(from, to)
    }

    /// ≙ `sub_631170`: активность выстрела ещё жива. Стрельба у сцены одна (`CombatInFlight::shot`) — её наличие и есть «ещё идёт».
    fn script_shot_running(&self, _shooter: &str) -> bool {
        self.inflight.shot.is_some()
    }

    /// kill-режим ≙ `sub_518BC0(цель, виновник)` из `sub_631170`: безусловная гибель с полным здоровьем. [`Self::debug_kill_body`] стоит на этом пути (`retire_dead_body` называет его скриптовой дверью `sub_631170`):
    /// оповещение `3` с виновником, реплика смерти, стратегия гибели, снятие записи.
    fn script_kill_by(&mut self, target: &str, perpetrator: Option<&str>) {
        // Акт держит `runtime::with`, а гибель оповещает кампанию тем же `with`: заявка кладётся в очередь и исполняется кадром ниже.
        self.world
            .script_kill_queue
            .push((target.to_owned(), perpetrator.map(str::to_owned)));
    }

    /// ≙ `sub_5C6A50(name)` → `sub_5164E0` → `sub_546990(e)` — где тело с этим `sys_id` СЕЙЧАС:
    /// идущее тело живёт в `ActiveMovement::body`, а [`PopulationPlacement::position`] пишется
    /// лишь по концу ходьбы (`Self::advance_active_movement`); у оригинала сущность и есть ходок,
    /// иначе `camfollow` встал бы на гекс отправления (`Self::advance_camera_take`); `sub_5C6A50`
    /// выдал бы и сущность, чья стратегия гибели не отдала слот. ⚠️ ТРУП — не ответ, `{ВЫВ}` из
    /// структуры, не замер: выдаёт ли итератор `sub_5C6A50` (`sub_5205F0(reg, it, 0x700, 0xFF, …)`)
    /// мёртвую сущность, не установлено; выдавать не может — эмиттер смерти `sub_5D0020` кладёт
    /// позицию жертвы в карту ВТОРОГО шага `camfocus` (идёт только при промахе первого): реестр с
    /// мёртвыми сделал бы запись недостижимой (вывод). Проверка [`PopulationPlacement::corpse`]
    /// вместе с [`Self::is_gone`] нужна тесту `debug_kill_body` (шов кладёт труп, не опустошая HP)
    /// и сущности, чья стратегия гибели не отдаёт слот
    /// ([`crate::logic::death::DeathStrategy::FeralCar`]).
    fn entity_position(&self, sys_id: &str) -> Option<[f32; 3]> {
        let index = self
            .bodies()
            .find(|(_, placement)| {
                placement.sys_name == sys_id && !placement.is_gone() && placement.corpse.is_none()
            })
            .map(|(number, _)| number)?;
        if let Some(active) = self.movement.active.iter().find(|a| a.index == index) {
            return Some(active.body.position().to_array());
        }
        self.try_body(index).map(|placement| placement.position)
    }

    /// ≙ `sub_4315D0(objects, name)` → `+372/+376/+380` записи.
    /// `{ВЫВ}` три подряд float читаются как мировая ПОЗИЦИЯ объекта (`recon-script-04-acts` §Q9); у порта — трансляция матрицы размещения ([`crate::logic::objects::LevelObject::world`], векторы-строки, элементы 12/13/14, те же три читают эффекты `GameScene`).
    /// ⚠️ ПЕРВОЕ размещение имени побеждает: имена повторяются (`h_house` ставит две разные двери `edoor`, [`objects::LevelObjects::by_name`]); `sub_4315D0` — поиск с единственным ответом по тому же списку.
    fn object_position(&self, name: &str) -> Option<[f32; 3]> {
        let object = self.objects.level.by_name(name).next()?;
        let position = [object.world.0[12], object.world.0[13], object.world.0[14]];
        position
            .iter()
            .all(|value| value.is_finite())
            .then_some(position)
    }

    /// ≙ `sub_494300(cameraman, point, seconds)` — `Cameraman::MoveTo` через `Self::center_camera_on_over`, то есть через тот же поиск [`crate::logic::camera_focus::choose_focus_direction`] (`sub_4939E0`), что и любой другой фокус порта.
    /// ⚠️ Только целится, сознательно: `sub_494300` — лист, чистит ключевой трек оператора и кладёт новый; не трогает activity take `CameramanImp`, не запирает игрока, ничего не объявляет. Скриптовый полёт — обычный [`Camera::fly_to`], первое действие игрока мышью/клавиатурой отменяет его ([`Camera::cancel_flight`]).
    /// ⛔ Кто побеждает, когда скрипт и игрок хотят камеру одновременно, НЕ решено: приостановка `CameraRig::take` «потому что скрипт заговорил» была никем не замеренным архитектурным решением и молча ломала слежение; что оригинал делает с мышью во время скриптового хода, нигде не дизассемблировано,
    /// а катсцена запирает ввод другим механизмом (`ScriptSceneScreen`, D3). Открытый вопрос координатору (запрет 2), не ответ.
    fn camera_move_to(&mut self, point: [f32; 3], seconds: f32) {
        self.center_camera_on_over(point, seconds);
    }

    /// ≙ `PoL::CamSplineAct::start` `sub_631F90`: пролёт уровня по имени, `hold == 0` — целиком, иначе
    /// стоять в начальной позе `hold` секунд (`sub_440100`/`sub_440010` на `0`, два ключа
    /// `sub_441260` на `0` и `hold`); оператору — [`Camera::play_spline`].
    fn camera_spline(&mut self, name: &str, hold: f32) -> Option<f32> {
        let track = self.level_cameras().get(name)?.clone();
        let keys = if hold == 0.0 {
            track.keys
        } else {
            use crate::data::level::keyanim::{AngleKey, KeyTracks, TransKey};
            let pos = track.keys.sample_translation(0.0);
            let rot = track.keys.sample_rotation(0.0);
            KeyTracks {
                trans: vec![TransKey { t: 0.0, pos }, TransKey { t: hold, pos }],
                angles: vec![AngleKey { t: 0.0, rot }, AngleKey { t: hold, rot }],
            }
        };
        let duration = keys.duration();
        self.rig.camera.play_spline(&keys);
        self.cursor.pick_dirty = true;
        eprintln!(
            "kdrport level {}: camspline({name}, {hold}) -> {duration}s",
            self.level.name
        );
        Some(duration)
    }

    fn all_floors_shown(&self) -> bool {
        self.world.floor_visibility == FloorVisibility::All
    }

    /// Тот же байт, что клавиша `Home` ([`crate::level::gpu::FloorVisibility`]), второй писатель —
    /// `PoL::CamSplineAct` (через слот 76 уровня, граф вызовов его не видит).
    fn show_all_floors(&mut self, all: bool) {
        let wanted = if all {
            FloorVisibility::All
        } else {
            FloorVisibility::GroundOnly
        };
        if self.world.floor_visibility != wanted {
            self.world.floor_visibility = wanted;
            eprintln!(
                "kdrport level {}: floors {wanted:?} (camspline)",
                self.level.name
            );
        }
    }

    /// ≙ `sub_6341B0` (`0x6341B0`): сцена ждёт ухода виджета `"LoadingScreen"`. Чтение функции целиком (и почему уровень порта отвечает «открыто») — [`crate::logic::script_scene::ScriptSceneMode::gate_open`].
    fn scene_gate_open(&self) -> bool {
        crate::logic::script_scene::ScriptSceneMode::gate_open(self.ui.screens)
    }

    fn quiet_quest_talks(&self) -> bool {
        yolo_on(crate::core::config::YOLO_QUIET_QUESTS_KEY)
    }

    fn scene_mode_active(&self) -> bool {
        self.ui.scene_mode.is_active()
    }

    fn display_name_of(&self, sys_name: &str) -> Option<String> {
        let body = self.body_by_sys_name(sys_name)?;
        self.try_body(body)
            .map(|placement| placement.display_name.clone())
    }

    /// ≙ `SceneLock::SceneLock` (`sub_634B80`): запущена ещё одна `sscene`. `game.world.anispeed`, которого просит режим, возвращается наружу и ставится через `Self::set_anispeed`: живая смена перемасштабирует ЗАМЕРЕННЫЕ скорости корневого движения, это может сцена.
    fn enter_scene_mode(&mut self) {
        // «Помощник»: событие 10 шины игры (скриптовая сцена начинается).
        crate::logic::helper::event(&crate::logic::helper::HelperEvent::SceneStarted);
        let (width, height) = self.ui.scene_mode_size;
        let anispeed = self.world.anispeed;
        let stage = crate::logic::script_scene::SceneStage {
            hud: self.ui.hud.as_mut().map(|hud| &mut hud.screen),
            screens: &mut self.ui.screens,
            width,
            height,
        };
        if let Some(forced) = self.ui.scene_mode.acquire(stage, anispeed) {
            eprintln!(
                "kdrport level {}: sscene -- cutscene mode on, anispeed {anispeed} -> {forced}",
                self.level.name
            );
            self.set_anispeed(forced);
        }
    }

    /// ≙ `SceneLock::~SceneLock` (`sub_634BB0`).
    fn leave_scene_mode(&mut self) {
        let (width, height) = self.ui.scene_mode_size;
        let stage = crate::logic::script_scene::SceneStage {
            hud: self.ui.hud.as_mut().map(|hud| &mut hud.screen),
            screens: &mut self.ui.screens,
            width,
            height,
        };
        if let Some(restored) = self.ui.scene_mode.release(stage) {
            eprintln!(
                "kdrport level {}: sscene -- cutscene mode off, anispeed back to {restored}",
                self.level.name
            );
            self.set_anispeed(restored);
        }
    }

    /// Вся первая половина `sub_62FCD0`/`sub_550FB0` — в `GameScene::show_say_window`, здесь шов.
    fn say_show(&mut self, who: &str, phrase_key: &str) -> bool {
        self.show_say_window(who, phrase_key, crate::logic::say::SayOwner::Act, None)
    }

    /// ≙ жетон `DialogScreen+92`: пока `true`, вся очередь скриптовых актов стоит.
    fn say_window_open(&self) -> bool {
        self.say.window.as_ref().is_some_and(|window| window.open)
    }

    /// ≙ уборка после возврата из вложенного цикла.
    fn say_finish(&mut self) {
        self.finish_say_window();
    }
}
