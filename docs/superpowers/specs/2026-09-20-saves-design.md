# Дизайн сейв/лоада порта (KDR-147 / P9 / TD-M02, связка KDR-44)

Дата: 2026-09-20. Статус: **проект имплементации** (разведка снята с recon-кэша
`~/.cache/kdr-recon/kdgame/` и кода порта в этот же день). Формат — **портовый**:
состав и жизненный цикл состояния оригинала (`sub_50FD80`), не байт-совместимость.

Нормативные источники:

- `docs/audit/2026-09-10-behavior-parity.md` §1 P1 — состав/жизненный цикл состояния,
  критерий приёмки («убийство/расход/дверь/квест → новый процесс → сравнить»).
- `docs/audit/2026-09-12-top-down-parity.md` §1 TD-M02 — жизненный цикл `GameMenu.load →
  LoadingMenu (47A1F0)`, различение результата `47A4F0`, quicksave/quickload,
  «не заменять загрузку созданием новой карты».
- `docs/audit/2026-09-10-gameplay-followup.md` §1–2 — кошелёк D16 (`52BAD0`) и справочник
  D17 (`50EC10`, архивы-синглтоны).
- `docs/superpowers/specs/2026-09-17-audit-fix-program.md` P9 — «вне волн, после волн 1–4».
- `docs/superpowers/specs/2026-09-10-behavioral-parity-remediation.md` §P9 — сейв должен
  нести «тела/экипаж, деньги, предметы, квесты, знания, карту, RNG и состояния менеджеров».

---

## 1. Контракт оригинала (снято 2026-09-20, recon-кэш `code/00*.c`)

### 1.1 Полный сейв — `sub_50EC10` (this=игра, a2=поток; режим читается vtable+12 потока)

26 именованных кусков (`sub_491090(поток, …, "имя", 128)`), в порядке записи. Колонка
«порт» — куда это ложится в Rust-порте (см. §3).

| # | кусок | писатель/синглтон | порт |
|---|---|---|---|
| 1 | `logic_entities` | `sub_516550` — массив 256 слотов сущностей `0x70F648` | `crate::level::entities::HOLDER` → `logic::registry::Registry<Body>` (тела целиком) |
| 2 | `logic_level_data` | `sub_50EB10` → `sub_523C60` — сериализация уровня (`levels.dat`-секция текущей карты) | сцена пересобирается; вместо куска — door_memory текущей карты + камера |
| 3 | `logic_bureau` | `sub_5780E0` — счётчики рядовых `0x710E60` | `logic::kills::KillCounters` |
| 4 | `logic_news` | `sub_52BB00` → `NewsInfoPoolImp` `0x70FBE8` (vtable+16) | `pol::journal::NewsPool` |
| 5 | `logic_money` | `sub_52BAD0` — кошелёк `0x70FBAC` | `logic::trade::Purse` |
| 6 | `logic_diary` | `sub_52B890` → `DiaryManagerImp` `0x70FC04` (vtable+12) | `pol::journal::QuestLog` (Diary+keys) |
| 7 | `logic_levels` | `sub_52B920` — реестр карт `0x70FC14` | `GameScene::visited_levels` + `navigation_dirty` |
| 8 | `logic_camera_pool` | `sub_52B800` | `Incoming::camera_pose` + `person_camera_return` |
| 9 | `logic_shield_pool` | `sub_52BC60` | щиты — пока у порта нет владельца (см. §8) |
| 10 | `logic_objects_mgr` | `sub_57A760` — двери/употреблённые `0x710EE8` | `logic::door_memory::Memory` |
| 11 | `logic_enemy_detector` | `sub_576080` — менеджер фракций/отношений | `logic::alignment` + `Campaign::alignment_overrides` |
| 12 | `logic_player_spectator` | `sub_52BB60` (`0x70FBB4`, объект `sub_5854A0`) | наблюдатель вида из глаз — нет (§8) |
| 13 | `logic_depot` | `sub_537BD0` — склад `0x70FD10` | `GameScene::storebox: Option<StoreBoxState>` |
| 14 | `logic_players` | `sub_556C40` — игроки/кольцо ходов `0x70FEB8` (инициализация `=7`) | `turn_ring::TurnRing.current` |
| 15 | `logic_force_handbook` | `sub_50E750(&0x70F5C4)` | `Handbook.forces` |
| 16 | `logic_thing_handbook` | `sub_50E750(&0x70F5C8)` | `Handbook.things` |
| 17 | `logic_entity_handbook` | `sub_50E750(&0x70F5CC)` | `Handbook.entities` |
| 18 | `level_heroes_dead_list` | `DeadListImp<IsHero>` `sub_5795E0` (vtable+12) | `Kills.dead_heroes` |
| 19 | `level_traders_dead_list` | `DeadListImp<IsTrader>` `sub_579670` | `Kills.dead_traders` |
| 20 | `level_vehicles_dead_list` | `VehicleDeadList` `sub_579370` | veto-список техники (входит в счётчики порта; §8) |
| 21 | `level_all_dead_list` | `RespawnerDeadList` `sub_5792A0` | veto-список всего (там же) |
| 22 | `logic_scr_scenes` | `sub_555C50` — `SSceneMgrImp` `0x70FE88` | не идентифицирован (§8) |
| 23 | `logic_spawner` | `dword_70FD74` `UsualSpawner` (vtable+12) | `logic::campaign::Campaign` |
| 24 | `logic_menus` | `sub_54F5D0` | меню-состояние — порт не хранит (пересоздаётся) |
| 25 | `logic_risk_area` | `sub_52BBF0` — зоны огня `0x70FC28` | эффекты огня — нет (§8) |
| 26 | `logic_music_changer` | `sub_50E930` | `MusicDirector` — пересоздаётся |

Загрузка идёт тем же списком; на диске видны шаги прогресса `lgc_load_level_data`,
`lgc_load_players_data`, `lgc_load_menu_data` и `GameLogicDetail::SaveLoadBar` +
`EntityLoadProgressBar` (`sub_50FC80` — прогрузка тел с полосой). Перед записью/чтением
`sub_50EC10` дергает `sub_50B960` (снос сущностей по маске) и `sub_50E610`.

**Файл**: `<профиль>\saves\` (`0x477610`), имена слотов — из строк таблицы `sub_465200`:
`save0`, `save1`, `os_quicksave` (2 слота + быстрый). Версионный гейт — строка
`Wrong save version` (`sub_427870`/`sub_436BF0`); в потоковой части скриптов версия `>= 0x16`
(`sub_5C2A50`).

### 1.2 Автосохранение карты — `levels.dat`, `sub_50FD80(mode)`

Четыре именованных куска в секции на имя карты: `level_bureau_data` (`sub_5780E0` +
`sub_578240`), `level_objects_data` (`sub_57A760`+`sub_57A810` — деревья дверей и
употреблённых), `level_vehicles_dead_list` (`sub_579370`), `level_all_dead_list`
(`sub_5792A0`). Пишется при уходе с карты (событие 0 спавнера → `sub_5106E0` →
`sub_50FD80(1)`), читается при входе (`sub_50FD80(0)`), **пересоздаётся пустым** на новой
игре и при смене эпизода. У порта жизненный цикл уже перенесён (`logic::door_memory`,
`logic::kills::begin_level`); для сейв-файла отдельный файл **не нужен** — снапшоты этих
синглтонов кладутся в сейв (записанное отступление: один файл вместо двух).

### 1.3 Живое состояние скриптовой кампании (PoL::Persistent)

Контракт сериализации установлен разведкой (`docs/audit/recon-script-02-triggers.md` §4,
`recon-script-03-quests.md`): через «Persistent-поток» того же механизма сейва идут ровно —

- `Trigger.fired` (+29, u32);
- `Counter.value` (+16, i32); `initial`/гейты не сериализуются (восстанавливаются разбором);
- `Condition.{internal_state +17, enabled +19, state +18}` — по u32, порядок записи
  `ведущий 0, +17, +19, +18` (`sub_62F7C0`);
- `Quest`: `enabled +16`, `state +20`, три `task_states +44/48/52`, `short_circuit +96`,
  плюс разговорный номер `pre_success_talk +100` (`sub_626150`/`sub_625FE0`);
- `Task`: `internal +16`, `published +20`, `enabled +24`; `TaskList` — состояния детей;
  `EliminateTask` — свои поля (+28 группа, +40 уровень, **+60 список наблюдаемых тел**,
  +64 режим, +68 счётчик — счётчик живёт списком, TD-Q05b).

Кусок-носитель этих полей внутри списка §1.1 вызовом напрямую не виден (callgraph неполон
по виртуальным слотам) — см. §8, вопрос 1. Для порт-формата это неважно: состав и поля
фиксированы выше, пишем поимённо.

### 1.4 UI-тракт сейв/лоада

- **Сохранение доступно ТОЛЬКО изнутри игры.** `GameMenu` (`sub_47A1F0`) декодирует коды
  1=new, 2=load, 5=back — кнопки save у главного меню нет. Внутри игры: `ESC`/`M` →
  `OptionsScreen` режим 1 (`sub_4807E0`), кнопка `save` (+124) → `SaveLoad::setStrategy(1)`
  (`sub_4809B0`), `load` (+128) → `setStrategy(2)`; `ok` (+148) → `sub_47FA60`.
- **Мир на время меню остановлен**: `FormMgr::pump` (`0x54F6E0`) держит паузу уровня, пока
  есть ожидающая форма — сейв пишется по замороженному миру.
- **Гейты найденные** (боевого гейта в тракте нет):
  - сохранение: слот выбран (`sub_47E850` собирает `<профиль>\saves\<слот>`, пустое имя →
    отказ); перезапись непустого слота — вопрос `mm_resaving` (`sub_47DC30` →
    `sub_47A9C0`); после записи — экран `mm_gamesaved` (`sub_47A300`), флаг результата
    `экран-менеджер+88 → +28 = 2`;
  - загрузка: результат `+28 = 1`; неудача — экран `off_6F28A4`/`Wrong save version`;
    успешная загрузка ставит `OptionsScreen+160 = 2`, и `GameScreen` (весь уровень)
    **сносится целиком** (`sub_4654D0`) — уровень строится заново обычным входом, потом
    куски перезаписывают состояние. Тот же механизм, что у `exit`, только без вопроса.
- **Быстрые клавиши**: F5 = `sub_465200(shell,0,1)` quicksave, F9 = `sub_465200(shell,0,0)`
  quickload (`0x70DBC7`/`0x70DBCB`, `docs/audit/recon-keyboard-bindings.md`).
- **Второй вход** — режим 2 «загрузись или уходи» (`sub_6332F0`, экран проигрыша).

### 1.5 Когда оригинал РАЗРЕШАЕТ сейв (вывод)

Единственное фактическое окно — «уровень стоит на паузе под открытым меню». Гейтов «не в
бою / не в ходу / не в катсцене» в тракте сохранения **нет**: в бою меню открывается, мир
замирает, сейв пишется (летящие пули/незавершённые акты при этом теряются — кусков для них
нет). Гейтинг «мира в покое» у порта — сознательное ужесточение (§4).

### 1.6 Что оригинал НЕ сохраняет (и порт не должен)

- **Очередь актов** (`sub_5C2B60`) и жетоны pre_success — стековое состояние, куска нет.
- **Активные деятельности** (ходьба, полёт пули/гранаты, эффекты) — куска нет.
- **RNG `0x702B44`/`0x702B4C`**: полный проход по образу — эти слова трогают только
  `sub_67B9A0` (посев часами), `sub_67B9D0` (rand) и математика `sub_5107C0`/`sub_510BE0`.
  **В сейв генератор не попадает.** Порт всё же включит его в файл (§5, отступление R-1).
- **UI-переходное**: позиция курсора, лента сообщений (только счётчик изменений
  `dword_710F24` живёт в `logic_diary`-семействе), режимы оверлеев, вопрос-боксы.
- **Настройки/маска просмотренных роликов** — `system.cfg`, отдельный механизм (уже есть).
- `combat_mode` — производный флаг (`dword_7112EC+16`), пересчитывается.
- `+400` форсированного открытия дверей (`sub_4368E0`) — мимо `levels.dat` (KDR-132).

---

## 2. Инвентарь состояния порта (полный, с местами)

Все пути от `crates/kdgame/src/`. «Готовность» = выводит ли тип сегодня
`Serialize/Deserialize`: **ни один — serde в зависимостях kdgame нет** (проверено:
`Cargo.toml` kdgame и workspace — только `serde_json` в `mll_core`). Все типы ниже —
плоские данные (`String/Vec/BTreeMap/enum`), `derive` ложится без переделки; исключения
(`ObserverBus`, `Box<dyn Act/SidePlayer>`, GPU-хэндлы) в файл не идут по дизайну.

### 2.1 Кампания (кусок `campaign` + `pol`)

| состояние | тип/место | поля в файл | готовность |
|---|---|---|---|
| `Campaign` | `logic/campaign.rs:63` (синглтон thread-local) | `episode, phase, current_level, exits[8], blocked: Vec<String>, pending_entry` | derive |
| отношения фракций | `Campaign::alignment_overrides` (`campaign.rs:99`) | тот же вектор | derive |
| счётчики | `pol::counter::CounterNode` (`pol/counter.rs:64`) | `value` поимённо по `name`; `initial`/`inc_gate`/`dec_gate` восстанавливаются разбором | derive |
| отметки `strigger` | `pol::registry::TriggerNode.fired` (`pol/registry.rs:177`) | `fired` поимённо по `name` | derive |
| условия | `pol::cond::CondNode` (`pol/cond.rs:181`) | `initial, internal, state, enabled` (4 бита) поиндексно — порядок узлов детерминирован сборкой (`RegistryBuilder::build`) | derive |
| квесты | `pol::quest::QuestNode` (`pol/quest.rs:252`) | `enabled, master, state, task_states[3], short_circuit, pre_success_talk` | derive |
| задачи | `pol::task::TaskNode` (`pol/task.rs:210`) | `internal, published, enabled, watched: Vec<String>` (EliminateTask) | derive |
| убитые/живые | `Registry.corpses: BTreeSet<String>`, `heroes: BTreeSet<String>`, зеркала `level/phase/episode` (`pol/registry.rs:398-402`) | целиком | derive |
| дневник | `pol::journal::Diary { last_id, records }` (`pol/journal.rs:140`) + `QuestLog.keys` (`:289`) | целиком | derive |
| штамп дневника | `PolRuntime.journal_stamp` (`pol/runtime.rs:195`) | u64 | derive |
| новости | `pol::journal::NewsPool.items` (`pol/journal.rs:500`) | целиком | derive |
| разговоры | `PolRuntime.talks` (`runtime.rs:203`) | u64 | derive |
| **НЕ сохранять** | `queue: ActQueue`, `applied`, `fired: Vec<String>`, `bring_pending`, `bring_claims/suspended`, `talk_context`, `pending: FiredAct`, `quest_dirty/pre_success_pending` (`runtime.rs:171-207`, `registry.rs:354-407`) | пусто к моменту сейва (гейт §4) | — |

### 2.2 Мир и архивы запуска (куски `purse/handbook/kills/doors/levels/rng/turn`)

| состояние | тип/место | поля в файл | готовность |
|---|---|---|---|
| кошелёк | `logic::trade::Purse { amount, enabled }` (`trade.rs:818`) | оба | derive |
| справочник | `logic::handbook::Handbook` = 3 × `Archive { nodes: Vec<Node{sys_name,type_mask,flags}> }` (`handbook.rs:99,120,203`) | целиком (порядок головы-списка = `nodes[0]` свежайший — сохранить порядок) | derive |
| счётчики убийств | `logic::kills::KillCounters.records: Vec<CounterRecord{kind,people,label,zone,level,counter,generation}>` (`kills.rs:127,140`) | целиком | derive |
| убитые торговцы | `trade::DeadTraders` (`Kills.dead_traders`, `kills.rs:259`) | имена | derive |
| убитые герои | `kills::DeadHeroes.names` (`kills.rs:216`) | имена | derive |
| память карт | `logic::door_memory::Memory { levels: BTreeMap<String, LevelMemory{doors, used}> }` (`door_memory.rs:53,77`) | целиком | derive |
| реестр карт | `GameScene::visited_levels: Vec<String>` + `navigation_dirty` (`level/scene.rs:1411,1416`) | оба | derive |
| RNG | `logic::rng::Lehmer { integer_state, real_state }` (`rng.rs:168`) | оба u32 (отступление R-1) | derive |
| кольцо ходов | `logic::turn_ring::TurnRing.current` (`turn_ring.rs:269`) | usize (`NO_TURN` — вне хода) | derive |

### 2.3 Тела (кусок `entities`) — самая большая часть

Носитель — `logic::registry::Registry<Body>` (256 слотов, `level/entities.rs::HOLDER`,
живёт весь запуск; протокол `lease/stow/absorb/unstow`). Пишем **все живые записи**;
в файл идут:

| группа | поля | источник |
|---|---|---|
| идентификация | `sys_name, record, label, spawn_zone, team, section, spawn_hex, position, facing_degrees` | `PopulationPlacement` (`level/scene.rs:2259`) |
| статы | `wisdom(+bonus), accuracy_bonus, strength_bonus, reaction_bonus, sight_bonus, accuracy, strength, dexterity, reaction, mechanics, resistances, rank, intelligence, is_robot/is_tech, cannot_dismiss, danger_points, morale, behaviour, subteam, role, panic` | там же |
| здоровье/опыт | `health: Option<health::Health>, experience: Option<experience::Experience>, exp_for_kill, experience_for_hack, levelup[...], levelup_rise, regeneration, periodic_damage, fibre` | там же |
| ход/поза | `current_mp, mp_correction, movement, walk/run/crouch-скорости, gait, stance, alert, can_run, run_accuracy_debt, footprint_rings` | там же |
| инвентарь | `inventory: death::Inventory<carried::Carried>` (`logic/carried.rs:93` — enum из 13 вариантов, плоский), `fast_access(+slot), drawn_prop_kind` | там же |
| обзор/оружие | `sight, weapon_class, tech_weapon, tech_hit_effect/death_effect/death_damage/death_radius, is_vehicle, view_bone` | там же |
| носители | `carrier: Option<usize>, player_aboard, crew_count` (стратегию экипажа восстанавливает ленивая первая посадка — как в живой игре), `stock: Option<Vec<Carried>>` (прилавок, D22) | `Body` (`scene.rs:36400`) |
| смерть | `death_strategy` (enum `logic::death::DeathStrategy`) | `Body` |
| **НЕ сохранять** | `drawn/drawn_parked/stance_pools/playing/bus` — рендер и шина пересобираются при построении уровня | `Body` |

Порядок применения при загрузке = порядок оригинала: сначала обычное построение уровня
(таблицы расстановки, вето от списков убитых, память дверей), затем **перезапись** состояний
тел из сейва по номеру слота (у оригинала `logic_entities` пишется после сборки уровня,
`sub_50EC10` → `sub_50FC80`).

### 2.4 Сцена (куски `level_data/camera/depot/players`)

| состояние | тип/место | в файл? |
|---|---|---|
| камера | `camera.pose()` + `person_camera_return` (`scene.rs:742`) | да |
| склад/полка | `storebox: Option<StoreBoxState{name, items}>` + `storebox_open→false` (`scene.rs:1815,1967`) | да (`items` = `Vec<Carried>`) |
| текущий уровень | `level_name` (`scene.rs:438`) | да (ключ секции doors/kills) |
| штамп справочника | `handbook_stamp, journal_stamp` (`scene.rs:1398,1564`) | да (два u64, ≙ `dword_710F24`) |
| выделение | `selected: Option<usize>` (`scene.rs:760`) | **нет** — вход на уровень сам выделяет бойца (`select_on_level_entry`, как у оригинала) |
| бой | `combat_mode`/`in_combat` — производный от видимости | **нет** |
| скрытый ход | `camera_mask: hidden_movement::CameraMask` (`scene.rs:1262`) — собирается из настроек | **нет** |
| сетки/оверлеи/курсор/кадр | `grid_overlay*`, `cursor_*`, `frame_size`, `pending_stance_pools` | **нет** — производные кадра |

---

## 3. Формат порта

1. **Зависимости**: добавить в `crates/kdgame/Cargo.toml` `serde = { version = "1",
   features = ["derive"] }` и `bincode = "1.3"` (сейчас их нет нигде, кроме `serde_json` в
   `mll_core`). Обоснование: все сериализуемые типы — плоские структуры/enum, derive
   закрывает 100% инвентаря §2; bincode — компактный детерминированный бинарник без схемы.
2. **Файлы**: `<игра>/saves/save0.kdr`, `save1.kdr`, `quicksave.kdr` — имена слотов
   наследуют строки оригинала (`save0`/`save1`/`os_quicksave`). Каталог — рядом с
   `Data/` корня, который уже умеет находить `shell::app::base_dir`.
3. **Шапка**: `struct SaveHeader { magic: [u8;7] = b"KDRSAVE", format_version: u32,
   level: String, episode: i32, phase: i32, unix_time: u64 }`. Несовпадение
   `format_version` → ошибка «Wrong save version»-класса (гейт оригинала `sub_427870`).
4. **Тело**: один корневой `struct SaveData { header, campaign, pol, purse, handbook,
   kills, doors, levels_visited, rng, turn_current, entities: Vec<SaveBody> (по слотам
   возрастанием), camera, depot, stamps }`. Порядок полей = порядок кусков `sub_50EC10`
   (§1.1) — документирует соответствие и делает будущие куски простыми `Option`-полями
   в конце структуры (обратная совместимость внутри порт-формата).
5. **Адресация PoL-состояния** — **поимённо**, не поиндексно
   (`Vec<(name, …)>` для счётчиков и триггеров): устойчиво к изменению порядка разбора
   `.act` и читаемо в тесте. Условия/квесты/задачи — поиндексно (порядок
   `RegistryBuilder::build` детерминирован: сортировка файлов + порядок объявлений),
   с `len()`-проверкой на загрузке.
6. **Отступления от оригинала (записанные, по регламенту)**:
   - **R-1**: RNG в файле (оригинал не пишет) — без него приёмка P1 «сравнить следующий
     ход через новый процесс» невыполнима в принципе.
   - **R-2**: один файл на слот вместо пары `<слот>`+`levels.dat` — память карт едет в сейве.
   - **R-3**: гейт «мир осел» (§4) — строже оригинала, устраняет класс потерь, который у
     оригинала просто никем не замечен.

---

## 4. Когда можно сохранять (гейт порта)

Сейв разрешён из окна игры, когда мир «осел» — все условия проверяемы готовыми швами:

```
!pol.script_holds_the_game()          // очередь актов пуста (runtime.rs:680)
&& pol.bring_deliveries_settled()     // нет подвешенного bring-вопроса (runtime.rs:705)
&& self.movie.is_none()               // не идёт ролик (scene.rs:529)
&& self.active_movement.is_none()     // никто не идёт
&& self.player_turn_walk.is_end()     // обход хода завершён (scene.rs:633)
&& self.question.is_none()            // нет модального вопроса
```

Загрузка гейтов не требует (уровень всё равно строится заново). F9 в бою = загрузка
разрешена, F5 в бою = отказ с техническим сообщением в ленту (отступление R-3; оригинал
разрешил бы, но потерял бы ход боя — воспроизводить порчу смысла нет, это записано).

---

## 5. Интеграция (точки порта)

| точка | файл:строка | сейчас | станет |
|---|---|---|---|
| главное меню, `load` | `core/boot.rs:129` | `("GameMenu", Load) → Transition::None` | `Transition::Goto("LoadMenu")`-эквивалент: новая лёгкая форма списка слотов (портовый `LoadingMenu 47A1F0`); выбор слота → `LoadingScene` + apply |
| `-load` при старте | `core/boot.rs:12-24` (`GameRoute::DeferredLoad`) + `shell/app.rs:115` | `GameScene::diagnostic_node` | читать файл → `LoadingScene::node` с `Incoming` из сейва + apply |
| новая игра (сброс) | `shell/scenes.rs:793-795` | `runtime::reset()` | без изменений (TD-M04 уже готов); сейвы новых игр не касаются |
| меню в игре, `load` | `level/scene.rs:12633` `pump_ingame_menu` → `OptionsOutcome::Load` → `switch_to_main_menu` | уход в меню | выбор слота → `LoadingScene` + apply (⟙ `OptionsScreen+160=2`, снос уровня) |
| панель SaveLoad | `shell/options_screen.rs:47,95,107` (`Panel::SaveLoad` «не рисуется») | не рисуется | рисуется в волне 3: две строки слотов + quicksave, состояние «пусто» |
| быстрые клавиши | `level/scene.rs` обработчик клавиш (рядом с `open_ingame_menu:12485`) | нет F5/F9 | F5 → сейв в `quicksave` (гейт §4), F9 → лоад |
| перезапись слота | — | нет | вопрос `mm_resaving` через готовый `shell::question_box::QuestionBox` (шов `GameScene::question` уже есть) |
| «игра сохранена» | — | нет | строка в ленту сообщений (паритет `mm_gamesaved` — в оригинале отдельный экран; лента дешевле и не ломает вёрстку; пометить как отступление) |
| загрузка кампании | `logic/pol/runtime.rs:1239-1253` (`install/reset`) | тестовые швы | `runtime::restore(SavePol)` — новый публичный вход: rebuild из исходников + перезапись живых полей (никогда не `reset` в живой игре) |
| снапшоты синглтонов | `logic/kills.rs`, `logic/door_memory.rs`, `logic/campaign.rs` | `with/peek` + `reset_for_new_game/tests` | добавить `snapshot() -> X` / `restore(X)` рядом с существующими; `campaign::with` уже даёт мутацию |
| реестр тел | `level/entities.rs::HOLDER` | `lease/stow/absorb/unstow` | сейв снимает `Registry<Body>` сцены напрямую (сцена — арендатор и владеет им в этот момент); restore = перезапись записей после сборки |
| кошелёк/справочник в лоаде | `level/scene.rs:31685/31831` `Incoming { purse, handbook, rng, maps, … }` | едет между картами | `Incoming` собирается **из сейва** при лоаде — вторая точка построения того же struct |
| сцена → файл | `GameScene` (`scene.rs:428`) | — | `fn snapshot(&self) -> SaveData` + `fn apply_loaded(&mut self, &SaveData)`; вызываются из `LoadingScene` после `load_arriving` |

## 6. Тесты-приёмка (из аудита P1 + TD-M02)

Файл `crates/kdgame/tests/parity_saves.rs` (проба P1 переносится сюда по правилу §2
программы исправлений). «Новый процесс» в тесте = `pol::runtime::reset()` +
`campaign::reset()` + `kills::reset_for_tests()` + `door_memory::reset_for_tests()` +
новая сцена — те же швы, что у тестов волн 2–3.

1. **Цикл P1**: реальная карта (`h_house`); убить тело, потратить патроны, открыть дверь
   кликом, взять квест (`addrec`-триггер), потратить деньги → `snapshot()` → сброс всех
   синглтонов → новая сцена + `apply_loaded` → сравнить: состав и HP отряда, труп на месте,
   боезапас, дверь (`door_memory::level_snapshot`), состояние квеста
   (`registry().quest(id).state`), кошелёк. Далее **следующий ход** — сравнить события
   хода (старт/конец, сигналы `fired()`), не только первый кадр.
2. **strigger не переигрывается**: одноразовый триггер сработал → сейв/лоад → триггер
   остаётся `fired == true`, сцена не проигрывается второй раз (В3
   `recon-revisit-phase-and-one-shot-triggers.md`).
3. **Вербовка/телo между слотами**: номер сущности завербованного переживает сейв/лоад
   (R8: тела и номера живут в `Registry<Body>`).
4. **Быстрый слот**: F5-эквивалент пишет `quicksave.kdr`, F9 читает; при пустом файле —
   отказ без паники (гейт `sub_47E850`).
5. **Версия**: файл с чужим `format_version` → ошибка, сцена живёт (⟙ `Wrong save version`).
6. **Гейт**: при непустой очереди актов `snapshot()` недостижим (запрет самим API —
   `snapshot` возвращает `Result` и ошибается на гейте).

## 7. План волн (каждая волна независимо зелёная)

| волна | состав | оценка |
|---|---|---|
| **1. Скелет + кампания** | deps serde/bincode; `SaveHeader/SaveData` (пустые `Option`-куски); `snapshot/restore` для `Campaign`, `PolRuntime` (поимённые counters/triggers + cond/quest/task + journal/news/stamps), `Purse`, `Handbook`, visited; `runtime::restore`; тесты 1 (квест-часть), 2, 5; `-load` восстанавливает кампанию в свежую сцену | ~600–900 строк кода + ~300 тестов; 1–2 сессии |
| **2. Мир и тела** | `SaveBody` (extract/apply ~50 полей), снапшоты `Kills`, `door_memory`, `Lehmer`, `TurnRing.current`, прилавок `stock`/`storebox`, камера; apply после сборки уровня в `LoadingScene`; тесты 1 (мир-часть полностью), 3 | ~1000–1500 строк + ~400 тестов; 2–3 сессии (крупнейшая волна — риск в `PopulationPlacement`) |
| **3. UI и ошибки** | `LoadMenu` главного меню (boot.rs:129), панель `SaveLoad` в `options_screen.rs`, F5/F9, вопрос перезаписи, «сохранено» в ленту, ошибки чтения/версии, слоты; тесты 4, 6 | ~600–1000 строк + ~200 тестов; 1–2 сессии |

Порядок сознательно даёт играбельный результат уже в волне 1–2 через `-load`; UI — косметика
поверх работающего формата.

## 8. Открытые вопросы (что не удалось дочитать)

1. **Кусок-носитель PoL::Persistent** внутри списка §1.1: `Trigger.fired`/`Counter.value`
   сериализуются (факт установлен, `recon-script-02` §4), но ни один из 26 писателей не
   ссылается на `dword_711328` напрямую — запись идёт через виртуальный слот одного из
   vtable-диспатчерских кусков (`logic_scr_scenes`/`SSceneMgrImp` `0x70FE88` — главный
   кандидат; callgraph.tsv неполон по виртуальным вызовам). Для порт-формата некритично
   (пишем состав, не имена кусков), но для полноты recon — дочитать `SSceneMgrImp`.
2. **`logic_level_data` (`sub_523C60`)**: что именно сериализует уровень сверх дверей
   (модификации сетки? декали?) — тело не прочитано. Порт компенсирует пересборкой уровня;
   если у оригинала там живёт ещё что-то видимое — всплывёт глазной проверкой волны 2.
3. **`logic_shield_pool` (`sub_52BC60`)** и **`logic_player_spectator`** — владельцы
   не установлены; у порта щиты существуют как предмет, пула нет. Пометить в KNOWN_DIVERGENCES.
4. **`logic_risk_area`** (зоны огня `0x70FC28`) — порт переносит огонь (волна 6/P10);
   решение «сохранять ли горящие зоны» отложить до той волны (кусок зарезервирован `Option`'ом).
5. **Открываемость меню во время ролика/катсцены** (`sub_56B350` — не дочитан): есть ли у
   оригинала запрет ESC в этот момент. Портовый гейт §4 закрывает и это, но доказательство
   по оригиналу осталось за кадром.
6. **Семантика `logic_players`** (инициализация `=7`): текущая сторона кольца или счётчик
   игроков — не различено; порт пишет `TurnRing.current`, наблюдаемо эквивалентно.
