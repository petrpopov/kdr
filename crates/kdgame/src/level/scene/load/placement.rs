//! Загрузка уровня: `PopulationPlacement` — запись о размещённом теле (общий вид для логики и тестов).

use crate::level::scene::*;

/// One body [`load_population`] placed, reduced to what a debug overlay or a future
/// selection feature needs to look it up by hex or filter it by team/section -- see
/// [`GameScene::bodies`]'s own doc for why this exists as its own slim type instead
/// of either a single `Option<usize>` or the full [`PlacedCharacter`].
///
/// Grew three more fields ([`Self::position`], [`Self::sys_name`], [`Self::record`]) beyond
/// the original M5.3 `hex`/`team`/`section` trio: [`GameScene::select`]'s diagnostic print (the
/// 2026-08-01 overlapping-characters investigation's own explicit requirement -- see
/// `docs/bugs/2026-08-01-overlapping-characters.md`'s closing checklist) needs a selected body's
/// `sys_name`/`record`/world position, and [`crate::logic::pick::pick_ray`]'s body candidates need
/// a position to build a pick cylinder around -- both cheaper to carry here, alongside the fields
/// this struct already existed for, than to re-derive from [`Self::hex`] (position: cheap, just a
/// [`Grid::hexes`] re-index) or plumb a second parallel list through [`load_population`] (sys_name/
/// record: not derivable from `hex`/`team`/`section` at all).
/// Serde — размещение ЕСТЬ нагрузка куска `logic_entities` сейва
/// (проект `docs/superpowers/specs/2026-09-20-saves-design.md` §2.3: «пишем все живые
/// записи», derive закрывает состав целиком — все поля плоские; рендер-кэши и шина лежат
/// НА [`Body`] рядом и в файл не идут).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PopulationPlacement {
    /// Index into the level's [`Grid::hexes`].
    pub hex: usize,
    /// M8 (A): this body's `view_bone` — the bone the view-from-a-soldier camera rides
    /// ([`crate::logic::people::PersonInfo::view_bone`]).
    ///
    /// `Bip01 Head` on 164 of `people.txt`'s 166 rows, `Bip02 Head` on one, `Bone09` on one, blank
    /// on four. Blank means the camera cannot attach at all, which is the original's own outcome:
    /// `sub_4B7C10` drops the strategy when `sub_444E70(mesh, name)` does not find the bone.
    pub view_bone: String,
    /// M9: this body is a `tech.txt` vehicle rather than a `people.txt` person.
    ///
    /// A vehicle has no inventory, so the ordinary "weapon in hands" test answers `false` for every
    /// one of them -- which is what sent all five vehicles of the `r4` live run into a weapon hunt
    /// their own node class does not even have a state for.
    pub is_vehicle: bool,
    /// That vehicle's built-in gun, already in the shape the shot pipeline reads
    /// ([`crate::logic::people::TechInfo::as_weapon`]). `None` both for a person and for a vehicle
    /// whose `tech.txt` row has no weapon at all (`armored_vechicle`: zeroes across every damage,
    /// range and accuracy column).
    pub tech_weapon: Option<crate::logic::items::WeaponInfo>,
    /// M11-fix: that same vehicle gun's `hit_effect` -- the particle the original plays where its
    /// shot LANDS, off its own `tech.txt` row.
    ///
    /// Kept beside [`Self::tech_weapon`] rather than inside it because
    /// [`crate::logic::people::TechInfo::as_weapon`] structurally cannot carry it:
    /// [`crate::logic::items::WeaponInfo`] mirrors `weapons.txt`, and that table has no
    /// `hit_effect` column at all (measured on the shipped header, which carries only
    /// `flash_effect_name`). Inventing the field on `WeaponInfo` would put a column into
    /// `weapons.txt` that the shipped data does not have; snapshotting it here, exactly the way
    /// [`Self::tech_weapon`] itself is snapshotted, invents nothing.
    ///
    /// Empty for a person -- a person's hit effect is authored on the CARTRIDGE
    /// ([`crate::logic::items::AmmoInfo::hit_effect`]) and is read live from the item tables at the
    /// shot, so it needs no snapshot -- and for the 47 unarmed `tech.txt` rows whose cell is blank.
    pub tech_hit_effect: String,
    /// **§5.3**: `tech.txt`'s `death_effect` — имя системы, которую `VehicleDeathStrategy`
    /// (`sub_5824F0`) играет масштабом `1.8` в точке погибшей машины ([ДАН] `patrol_drone` →
    /// `hit_small_explosion`, `cyber_spider` → `hit_large_g_explosion`, `mini_bus` →
    /// `hit_huge_g_explosion`). Snapshotted at load like [`Self::tech_hit_effect`], for the same
    /// reason: [`crate::logic::people::PeopleTables`] does not outlive the population build.
    /// Empty for a person.
    pub tech_death_effect: String,
    /// **§5.4**: `tech.txt`'s `death_damage` — урон по площади при гибели техники.
    /// `sub_585100` (`EntityDamagerImp` слот 1) при бите `0x20` берёт пару «количество, тип» и
    /// `death_radius` и проводит НАСТОЯЩИЙ взрыв (`sub_430BD0`). `TechDamage::default()` (0, None)
    /// у человека и у строк без урона.
    pub tech_death_damage: TechDamage,
    /// **§5.4**: `tech.txt`'s `death_radius` — радиус того взрыва. `0.0` у человека.
    pub tech_death_radius: f32,
    /// M10: how many rings of cells AROUND [`Self::hex`] this body also occupies —
    /// [`crate::logic::people::TechSize::occupied_rings`] of its `tech.txt` row, and `0` for every
    /// `people.txt` person (the human branch of the engine's own occupancy visitor never sets a
    /// size, recon note `0x55D210`).
    ///
    /// Feeds [`crate::logic::hex::footprint`] wherever this port asks "which cells are taken":
    /// [`GameScene::occupancy_by_hex`] and the spawner's own occupied set. Before M10 every body
    /// took exactly one cell, which is how the `r4` live run ended up with two `large`
    /// `armored_vechicle`s standing on adjacent hexes with their models interpenetrating.
    pub footprint_rings: usize,
    /// M9: the hex this body was PLACED on, which never changes as it walks.
    ///
    /// A civilian's wander square is drawn around this, not around wherever it currently stands
    /// (`CircleCheckPoints` captures the position once, in `sub_5221F0`) -- which is the difference
    /// between a body milling about near its own house and one drifting across the map.
    pub spawn_hex: usize,
    /// Курс при расстановке — `sub_5A8910`'s «исходное направление»
    /// FixedTech (`+40` узла, куда возврат-НАПРАВЛЕНИЕ разворачивает машину). У порта
    /// узлового поля нет — снимок при размещении, как [`PopulationPlacement::spawn_hex`].
    pub spawn_facing_degrees: f32,
    pub team: String,
    pub section: Section,
    /// Copied verbatim from [`crate::logic::spawn_runtime::PlacedCharacter::position`] (itself
    /// `Grid::hexes[hex].center`) -- kept alongside `hex` rather than re-derived on every read so
    /// a per-mouse-move picker ([`crate::logic::pick::pick_ray`]) does not need `&Grid` just to
    /// build its body candidate list.
    pub position: [f32; 3],
    /// b: `PlacedCharacterInstance::facing_degrees`'s own value for this body -- copied
    /// verbatim from [`crate::logic::spawn_runtime::PlacedCharacter::facing_degrees`], the same
    /// already-converted angle the drawn instance carries, kept here too so
    /// [`GameScene::start_move_to_cursor`] can compute a body's turn-before-walking heading
    /// ([`crate::logic::movement::MovingBody::start`]) without re-deriving it from the raw
    /// clock-face reading a second time. In the stored convention throughout
    /// ([`crate::logic::facing`]): `RotZ(facing_degrees)` is the body's world transform, and the
    /// direction it LOOKS is [`crate::logic::facing::forward`] of it, never the angle itself.
    pub facing_degrees: f32,
    /// [`crate::logic::spawn_runtime::PlacedCharacter::person`] -- the `sys_name` this body was
    /// created from, matching the task brief's own "show its `sys_name`" wording.
    pub sys_name: String,
    /// [`crate::logic::spawn_runtime::PlacedCharacter::record`] -- the 1-based spawn-table record
    /// number this body came from (several bodies from a `quantity > 1` entry share one).
    pub record: usize,
    /// `SpawnEntry::label` этой строки расстановки — снимок при загрузке, тем же путём,
    /// что [`Self::record`]: таблицы не переживают загрузку, а смерть
    /// ([`Self::respawner_hears_a_death`]) ищет счётчик записи по ключу `(people, label, zone)`.
    /// Пустой у тела отряда ([`crate::logic::squad::land`], `record == 0`).
    pub label: String,
    /// `SpawnEntry::zone` той же строки — третий столбец ключа счётчика; см.
    /// [`Self::label`].
    pub spawn_zone: String,
    /// `people.txt`'s `wisdom` column, snapshotted at load the way [`Self::walk_speed`] and
    /// [`Self::tech_weapon`] are, because the tables are dropped once the population is built.
    ///
    /// This is what `sub_566F50` compares `usewisdom` against, through
    /// `sub_516C50(sub_516680(person))` = `*(params + 32) + *(params + 72)`. **Only the first term
    /// is here**: the second is the implant/equipment BONUS side of the same stat pair (the
    /// strength accessor `sub_516760` has the identical `base + base + 40` shape), and this port
    /// applies no stat bonuses to `wisdom` anywhere, so adding a term that is always zero would
    /// only look like it had been reproduced. `0` for a vehicle, which has no `people.txt` row.
    ///
    /// ⚠️ **M8 block 8 made the second term real** -- see [`Self::wisdom_bonus`] and
    /// [`crate::logic::hack::wisdom_eff`], which is that same `sub_516C50`, disassembled
    /// (`mov eax, [ecx+0x48]; add eax, [ecx+0x20]`) and covered by a golden table. The DOOR path
    /// above deliberately still reads the base alone: changing what `sub_566F50` compares is a
    /// behaviour change to a shipped, tested mechanic and belongs to a task that measures it, not
    /// to this one. Flagged here so the inconsistency is a known debt rather than a discovery.
    pub wisdom: i32,
    /// M8 block 8: the SECOND term of `sub_516C50` -- what this body's worn equipment adds to its
    /// wisdom ([`crate::logic::implants::Bonuses::wisdom`], the `basic_effect_type = wisdom` rows
    /// of `equipment.txt`). Snapshotted beside [`Self::wisdom`] at load, from the same `worn`
    /// bonuses [`Self::resistances`] is already built from. `0` for a vehicle or a trader.
    pub wisdom_bonus: i32,
    /// **≙ `A[20]`** — живой бонус точности, `sub_516CD0` type 5
    /// (`A[20] += amount`). Второе слагаемое действующего канала точности
    /// (`A[10] + A[20]`): его читают лист персонажа ([`hero_trait_values`]) и выстрел
    /// ([`GameScene::fire_between`]'s `unit_accuracy`). Стартует с ношеного (`worn`) при
    /// построении тела, растёт при установке импланта.
    pub accuracy_bonus: i32,
    /// **≙ `H[68]`** — ДОЛГ точности за бег: то, что слот 1
    /// `DecAccuracyDrv` (`sub_5C0720`) на завершении бегового движения снял с канала
    /// `A[10]` (`sub_518C80`) и той же суммой положил в накопитель восстановления
    /// (`sub_514120`, контракт §2.1). Штраф живёт В КАНАЛЕ: действующая точность —
    /// [`Self::effective_accuracy`] = база + бонус − этот долг, и её же читают выстрел и
    /// лист ([`hero_trait_values`]). Начало хода тела (`sub_530710`, §2.2 шаг 2) снимает с
    /// канала ДО 20 в ход (`accuracy::ACCURACY_RECOVERY_LIMIT`), гася долг восстановленной
    /// частью — остаток переходит на следующие ходы. Один знак вместо «12 очередей по три
    /// значения» (`sub_51FED0`): электрическое происхождение очередей (`sub_514350`) в порт
    /// не переносилось, и «не выдумывать» их здесь нет оснований — долг бега честно
    /// описывается одним числом.
    pub run_accuracy_debt: i32,
    /// **≙ `A[21]`** — живой бонус силы, `sub_516CD0` type 3. Второе
    /// слагаемое `sub_516760` (`A[11] + A[21]`); читается листом. Старт с `worn`, рост при
    /// установке.
    pub strength_bonus: i32,
    /// **≙ `A[22]`** — живой бонус реакции, `sub_516CD0` type 4; лист.
    pub reaction_bonus: i32,
    /// **≙ `A[19]`** — НАКОПЛЕННАЯ РЕГЕНЕРАЦИЯ, не «бонус к максимуму HP»:
    /// `sub_516CD0` type 2 (`A[19] += amount`), а читает конец `sub_530710` — начало хода тела
    /// лечит на это значение через общий кламп (контракт §1.2). Старт с `worn.health`
    /// (метаболизм/авто-аптечка спавна), рост при установке health-импланта.
    pub regeneration: i32,
    /// **≙ `A.float[26]`** — живой бонус зрения, `sub_516CD0` type 0
    /// (единственный float-канал: `A.float[26] += float(amount)`); лист прибавляет его к
    /// радиусу ([`hero_trait_values`]). Старт с `worn.sight`, рост при установке.
    pub sight_bonus: f32,
    /// Применённое распределение очков: восемь сумм,
    /// списанных [`GameScene::leveluper_commit`] (`589840`) при закрытии листа персонажа или
    /// смене героя, в порядке [`crate::logic::levelup`] (сила, ловкость, реакция, точность,
    /// интеллект, механика, зрение, HP).
    ///
    /// Роли: для ловкости и механики (у оригинала каналы `A[13]`/`A[14]` БЕЗ пары-бонуса,
    /// `sub_581860`/`sub_5165A0`) это единственный канал — [`hero_trait_values`] прибавляет
    /// их к базе; для остальных индексов применённая сумма лежит в парных бонус-каналах
    /// (`accuracy_bonus`/`strength_bonus`/…), а этот массив остаётся БЛОКОМ B (правая колонка
    /// `maxstrength..maxhealth`, `sub_589BE0`): база + применённое, без бонусов снаряжения.
    /// HP — исключение: применение растит `health.max` напрямую, поэтому B(HP) читается
    /// оттуда же, а не как база + [`Self::levelup`].
    ///
    /// Нули при спавне: тело начинает без применённой прокачки, как у оригинала — блоки A и B
    /// свежего тела совпадают.
    pub levelup: [i32; crate::logic::levelup::TRAIT_COUNT],
    /// M8/B3-3: `people.txt`'s `rank` column, snapshotted the same way [`Self::wisdom`] is --
    /// `TraderInfo+4`'s counterpart on the PLAYER side of [`crate::logic::trade::rank_allows`]
    /// (`sub_5882C0`: `thing.min_rank <= rank`, `rank` read off the entity named `"player"`).
    ///
    /// This port has no distinguished `"player"` entity, only whichever body is
    /// [`GameScene::selected`] -- the same body whose purse and backpack the trade screen already
    /// shows, so its own rank is what [`GameScene::click_trade_slot`]'s `buy` handler reads. `0`
    /// for a vehicle or a trader, matching every other `people.txt` snapshot on this struct.
    pub rank: i32,

    /// `people.txt`/`tech.txt`, колонка `danger_points` — вес этого тела в
    /// «опасности», которой `EnemyMusicChanger` (`sub_50E110`) ведёт индекс боевой темы.
    /// Снимок при загрузке по той же причине, что `rank`/`intelligence`: таблицы не
    /// переживают `load_population`. Запись человека хранит колонку по смещению `+0x3C`
    /// (`[ДИЗ 0x519DDF: lea eax,[ebx+0x3C]` перед `operator>>(int&)`), записи техники —
    /// `+0x6C` (`[ДИЗ 0x51B0ED]`); читатели `[ДИЗ 0x516690: mov eax,[ecx+3C]]` и
    /// `[ДИЗ 0x537F40: mov eax,[ecx+6C]]`. `0` у торговца (ни той, ни другой таблицы).
    pub danger_points: i32,
    /// **V1c** `people.txt`, колонка `cannot_dismiss` — «этого бойца нельзя выгнать».
    ///
    /// Снимок нужен ради ОТРИЦАНИЯ этой колонки: `[ДИЗ]` `sub_5193A0` (`HumanInfoReader`) пишет
    /// байт `+108` структуры персонажа как `не cannot_dismiss` —
    /// `0x51A543..0x51A5AC` сравнивает ячейку с `yes`/`1`/`true` и кладёт `0` при совпадении,
    /// `1` иначе (`0x51A5B2 mov byte [edi+0x6c], al`); умолчание до разбора строки —
    /// `0x5195F1 mov word [ebx+0x6c], 0x101`, то есть `1`.
    ///
    /// Этот байт решает ДВА вопроса: предел отряда «5 на категорию» (`sub_5C64B0`) и «спрашивать
    /// ли игрока при вступлении» (`sub_5C62E0`: `+108 == 0` — не спрашивать).
    /// `[ДАН]` из 166 строк `people.txt` `cannot_dismiss = yes` стоит **ровно у одной, `player`**.
    /// ⇒ предел отряда на шипнутых данных — **6 персонажей: игрок плюс пять героев**.
    pub cannot_dismiss: bool,
    /// M8 block 8: `sub_517300` for this body -- its `tech.txt` `type` column reads `robot`, so it
    /// can be HACKED (gate 2 of [`crate::logic::hack::test`]). `false` for every person and for
    /// the 37 `type = tech` rows (cars, buses, gates), which the original refuses outright.
    pub is_robot: bool,
    /// **`N2.5`: `sub_517340` — колонка `type` этой строки `tech.txt` читается `tech`.**
    /// Разбор и адреса — [`crate::logic::hack::is_tech`]. `false` у человека, у торговца и у всех
    /// 22 роботов; `true` ровно у 37 строк техники.
    pub is_tech: bool,
    /// M8 block 8: `tech.txt::intelligence` (`sub_516C60` = `[data+0x44]`) -- how hard this robot
    /// is to hack. `0` for a person, which is also what the shipped `type = tech` rows carry.
    pub intelligence: i32,
    /// M8 block 8: `tech.txt::expirience_for_hack` (`sub_537FB0`) -- what the hacker is paid for
    /// taking this robot. The original's own column spelling carries the typo and so does this
    /// port; it is not "fixed" anywhere.
    pub experience_for_hack: i32,
    /// **`N2`: `tech.txt::capacity` — сколько мест в этом носителе.** Это `прототип+0x5C`,
    /// который читает `sub_4714E0` `[ДИЗ 0x4714E0: mov eax, [ecx + 0x5C]]`, а сравнивает со
    /// счётчиком экипажа слот 3 `sub_5804D0` `[ДИЗ 0x580515..0x58052C]`.
    ///
    /// Снимается при загрузке по той же причине, что [`Self::intelligence`] и
    /// [`Self::experience_for_hack`]: таблицы этой функции не переживают. `0` у человека, у
    /// торговца и у всех 22 роботов (измерено по `tech.txt`: колонка `capacity` не нулевая ровно у
    /// строк `type = tech`) — то есть посадить в них нельзя никого, и это ответ данных, а не
    /// отдельная проверка.
    pub carrier_capacity: i32,
    /// **`N2`: `tech.txt::drive` — какой навык нужен, чтобы сесть за руль этого носителя.**
    /// Это `прототип+0x60`, `sub_5165B0` `[ДИЗ 0x5165B0: mov eax, [ecx + 0x60]]`; сравнение —
    /// [`crate::logic::carrier::takes_the_wheel`].
    ///
    /// `[ДАН]` разброс по `tech.txt`: `20`–`35` у машин, `40`/`800` у городских автобусов,
    /// `100` у шагающих. `0` у людей, торговцев и роботов.
    pub driver_skill_required: i32,
    /// a: this body's movement-point facts (`logic::movepoints::character_movement`), computed
    /// ONCE at load time from its `people.txt` stats and carried items -- `None` for
    /// [`Section::Vehicles`]/[`Section::Traders`] (M5.5a's `unit_inv.txt` formulas are shown to
    /// apply to `people.txt` bodies only -- [`crate::logic::movepoints::character_movement`]'s own
    /// doc), or when `Scripts/pol/unit_inv.txt` itself failed to load (diagnosed separately, see
    /// [`load_population`]'s own `unit_inv` handling).
    ///
    /// A LOAD-TIME SNAPSHOT of this body's movement FORMULAS (per-hex price, carried weight, and
    /// what a fresh turn WOULD hand out) -- the live, spendable balance is [`Self::current_mp`],
    /// which is a different number the moment the body takes a step.
    pub movement: Option<crate::logic::movepoints::CharacterMovement>,
    /// This body's LIVE movement-point balance -- the `int` the original keeps in
    /// `stats[+0x0C]` (recon note `0x518DF0`), the one number every MP consumer in this port now
    /// reads. It falls as the body walks (`crate::logic::movepoints::spend_mp`, once per hex
    /// entered) and is ASSIGNED -- never added to -- at the start of its side's turn
    /// (`crate::logic::turn::mp_restore`, `sub_51FCC0`: the previous turn's remainder is
    /// NOT carried over).
    ///
    /// `None` exactly when [`Self::movement`] is `None` (a `tech.txt` vehicle -- which has its own
    /// separate pool at `core[+64]` in the original, not modelled here at all -- a trader, or no
    /// `unit_inv.txt`): "this port tracks no MP for this body", which is a different statement from
    /// `Some(0)`, "this body has spent everything it had".
    ///
    /// Initialised at load to [`crate::logic::movepoints::CharacterMovement::turn_start_mp`], i.e.
    /// as if the body's turn had just begun -- the original's own `sub_530710` does exactly that for
    /// the side that starts, and `GameScene::load` self-starts the player's turn immediately.
    pub current_mp: Option<i32>,
    /// turn26, шаг 4 `sub_530710` `[ДИЗ 0x530881..0x530897]`: величина, которая в начале
    /// хода тела ОТНИМАЕТСЯ от только что залитого баланса очков хода — оригинал читает поле
    /// `person+0xE8` и подаёт его с минусом в `sub_518DF0` (тот же шов
    /// [`crate::logic::movepoints::spend_mp`], что списывает гексы: боевой гейт и зажим нулём
    /// внутри). Шаг 1 заливает, шаг 4 отнимает обратно — потому порт, реализующий один шаг 1,
    /// перегрантит очки любому телу с ненулевым полем (снятая запись M5.6 в
    /// `oracle/KNOWN_DIVERGENCES.md`).
    ///
    /// ⚠️ Писателя поля порт не имеет, и у оригинала он тоже UNRESOLVED (заметка `0x530710`,
    /// «who writes +0xE8 … UNRESOLVED»): сейчас поле всегда 0, т.е. коррекция — готовый, но
    /// спящий механизм. Устанавливать его может будущая задача, которая разведает писателя
    /// (как KDR-50 для [`Self::periodic_damage`]); выдумывать источник вместо этого — запрет 2.
    pub mp_correction: i32,
    /// turn26, шаг 2b `sub_530710` `[ДИЗ 0x5307b8..0x530835]`: периодический урон в начале
    /// хода тела — оригинал читает поле `person+0xC4` и подаёт с минусом в `sub_5142C0`
    /// (единственный писатель живого HP), растит слоты штрафа (`sub_526B50`), тиражирует как
    /// `{amount, тип 6 = flame}` (таблица `sub_52FB70`), а при опустошённом пуле зовёт
    /// `sub_518BC0(тело, 0)` и ДОСРОЧНО завершает обработку тела.
    ///
    /// ⚠️ Писателя поля разведка не нашла ни в порту, ни в оригинале (UNRESOLVED, заметка
    /// `0x530710`): сейчас поле всегда 0. Это готовая read-сторона под «горящую землю» —
    /// её писатель первым сделает поле ненулевым; выдумывать источник заранее — запрет 2.
    /// Поле НЕ сгорает после применения: в `sub_530710` нет ни одной записи в +0xC4, урон
    /// повторяется каждый ход, пока кто-то не обнулит.
    pub periodic_damage: i32,
    /// b: this body's own `SimpleStand`/`class`/`Walk` root-motion speed -- the `Run` row's
    /// sibling measurement is [`Self::run_speed`], and which of the two a moving body is actually
    /// given depends on its live [`Self::gait`]
    /// (`crate::logic::movement::walking_speed`'s own doc), measured once at load time off the
    /// FIRST clip in that pool (deterministic -- any clip in the pool is an equally valid sample,
    /// and every caller wants the SAME number for a given body regardless of which variant its idle
    /// dispatch happens to be mid-playing). `None` for [`Section::Vehicles`]/[`Section::Traders`]
    /// (no `people.txt`-shaped species pool -- the same population [`Self::movement`] is already
    /// `None` for), or when the resolved `Walk` pool is empty (no `*_wk_*`/`*_walk_*` clips at all
    /// for this species/class -- rare but not unheard of on the shipped corpus).
    pub walk_speed: Option<f32>,
    /// This body's own `SimpleStand`/`class`/**`Run`** root-motion speed, measured exactly the
    /// way [`Self::walk_speed`] is (same [`crate::logic::movement::walking_speed`], same
    /// first-clip-of-the-pool rule) but off the `Run` row of the species matrix. `None` whenever
    /// that pool is empty -- which is the same condition [`Self::can_run`] is `false` for, so a body
    /// this port ever puts into [`crate::logic::movepoints::Gait::Run`] always has a number here.
    ///
    /// **The original has no run-speed constant.** Running is faster purely because the `Run` clip's
    /// own root track travels further per second than the `Walk` clip's does (measured on
    /// `human.txt`/`Pistol`: `p_st_walk` `2.70 u/s`, `p_st_run` `5.14 u/s` at the shipped
    /// `anispeed = 1.5`), so a port that measured only `Walk` and then ran the body at that speed
    /// would be inventing a number the data never states. Hence two fields, not a multiplier.
    pub run_speed: Option<f32>,
    /// This body's LIVE gait -- the original's `GraphHuman+44` (`1` running, `2` walking;
    /// recon note `0x545F70`). Written ONLY through [`GameScene::set_gait`], which applies
    /// `sub_545F70`'s veto; [`crate::logic::movepoints::Gait::Walk`] at load, exactly as the
    /// original starts.
    ///
    /// It survives the end of a turn on purpose ([`crate::logic::turn::mp_restore`] does
    /// not touch it): the original keeps the flag across turns and even across a save/load, where it
    /// is re-validated through `canRun` on the way back in (`0x545F70`'s note).
    pub gait: crate::logic::movepoints::Gait,
    /// This body's LIVE stance -- the original's `GraphHuman+48` (`1` crouching, `2`
    /// standing; recon note `0x545FC0`). Written ONLY through [`GameScene::set_stance`], which
    /// applies `sub_527F40`'s MP pre-check and `sub_514AF0`'s scuba veto and bills
    /// `mps_for_pose_change` (`7`); [`crate::logic::movepoints::Stance::SimpleStand`] at load,
    /// which is how a freshly constructed `GraphHuman` behaves — `sub_545720` writes a literal `0`
    /// into `+48` and every reader tests `== 1` ([`crate::logic::movepoints::Stance`]'s own doc,
    /// and [`crate::logic::movepoints::stance_change_cost`] for the one place that `0` is NOT
    /// equivalent to a `2`).
    ///
    /// Like [`Self::gait`], it survives the end of a turn
    /// ([`crate::logic::turn::mp_restore`] does not touch it) -- the original keeps both
    /// fields across turns and writes them to the save.
    ///
    /// **`R7`: `GuardStand` больше НЕ недостижим** — его производитель есть, это
    /// [`Self::alert`] (`GraphHuman+52`), а решает его `sub_528D60`. Прежняя запись здесь гласила
    /// «`GuardStand` unreachable in this port»; она снята вместе с записью в
    pub stance: crate::logic::movepoints::Stance,
    /// **`R7`: `GraphHuman+52`, «подрежим стояния»** — `true` ≙ `1` («вижу враждебного»),
    /// `false` ≙ `2` («никого не вижу»).
    ///
    /// `[ДИЗ 0x5460C0]` — единственный писатель поля, семь инструкций: `mov [ecx+0x34], eax`,
    /// затем переустановка стойки старым значением `[ecx+0x30]`. `[ДИЗ 0x546024..0x546032]` —
    /// единственный читатель: `cmp [edi+0x34], 2; setne al; inc eax`, то есть поза `2`
    /// ([`crate::logic::movepoints::Stance::GuardStand`]) при подрежиме `1` и поза `1`
    /// ([`crate::logic::movepoints::Stance::SimpleStand`]) при `2`.
    ///
    /// ⛔ **Отдельным полем — потому что у оригинала это отдельное поле.** У движка присед лежит
    /// в `GraphHuman+48`, а подрежим в `+52`, и присевшему телу подрежим всё равно пишут: он
    /// проявится, когда тело встанет. У порта [`Self::stance`] слил оба в один перечислимый тип,
    /// поэтому подрежим и хранится рядом, а не выводится из стойки.
    ///
    /// Кто пишет: [`GameScene::recompute_alert_stances`] ≙ `sub_510000` + `sub_528D60`.
    /// `false` при расстановке — так ведёт себя свежий `GraphHuman` (`sub_545720` кладёт в `+52`
    /// литеральную `2`).
    pub alert: bool,
    /// `sub_514AF0`'s (`canCrouch`) only input -- whether this body's `body` slot holds an
    /// armour whose `armors.txt` `suit` column reads `scuba`
    /// ([`crate::logic::movepoints::wears_scuba`]). Kept as its own field, rather than recomputed,
    /// because the tables it is derived from (`item_sets.txt`, `armors.txt`) are dropped when
    /// [`load_population`] returns -- the same reason [`Self::sight`]/[`Self::movement`] are
    /// snapshots.
    ///
    /// It is ALSO one of [`Self::can_run`]'s three terms, which is why a body carrying it can have
    /// `can_run` recomputed at a stance change without reopening any table.
    pub wears_scuba: bool,
    /// [`Self::walk_speed`]'s twin, measured off the **`Sit`** block's `Walk` row instead of
    /// the standing one -- what a CROUCHING body travels at. `None` when that cell resolves no clip
    /// (common: whole species leave the `Sit` block blank, `civilian.txt` among them).
    pub crouch_walk_speed: Option<f32>,
    /// [`Self::run_speed`]'s twin, off the `Sit` block's `Run` row. Reachable only through a
    /// script-level `SetRun` in the original, never through its UI (`Switch2Sit` forces a walk) --
    /// and likewise unreachable through this port's own two toggles, so this is measured for
    /// completeness and for [`Self::can_run`]'s recomputation, not because anything walks on it
    /// today.
    pub crouch_run_speed: Option<f32>,
    /// How many `Run` clips each stance block actually RESOLVED for this body --
    /// `[standing, crouching]`, indexed by [`Self::stance`]`.is_crouching()`. This is
    /// [`crate::logic::movepoints::can_run`]'s third term, kept per stance so [`Self::can_run`] can
    /// be recomputed the moment the stance changes without reopening the species file.
    ///
    /// **Why this had to become per-stance (M5.9 review finding).** `can_run` was resolved once, at
    /// `SimpleStand`, and then treated as a property of the BODY -- but its clip-count term is a
    /// property of the `(stance, class, Run)` CELL. `mortimer.txt` is the shipped counterexample,
    /// measured: its `Simple Stand` block fills `Run` under seven of the eight weapon classes (all
    /// but `Cannon`), while its `Sit` block fills it under `Grenade` ALONE -- so a crouched
    /// Mortimer holding anything but a grenade may not run, even though the standing verdict for
    /// the very same body says he may.
    pub run_clips_by_stance: [usize; 2],
    /// `sub_514A70`'s verdict for this body, resolved ONCE at load from the three things it
    /// depends on -- the armour worn in the `body` slot, the weapon class the `hands` slot put this
    /// body in, and whether its species/class actually carries a `Run` clip
    /// ([`crate::logic::movepoints::can_run`]'s own doc for all three).
    ///
    /// **Recomputed on every stance change** ([`GameScene::set_stance`]), because the third
    /// term reads the CURRENT stance's own `Run` cell -- see [`Self::run_clips_by_stance`].
    ///
    /// **The original re-validates this**, because all three inputs can change: `sub_520290` re-runs
    /// `setGait` after an equipment change, and a body already running is walked by the same veto.
    /// This port has no live equipment changes at all (a body's `hands`/`body` cells are fixed at
    /// spawn), so a load-time resolution is exact here rather than a snapshot that can go stale --
    /// the moment inventory becomes mutable, this field has to be recomputed at that seam and
    /// [`GameScene::set_gait`] re-run, which is why the veto lives in a `pub` predicate rather than
    /// inline in the loader.
    pub can_run: bool,
    /// Which `species/*.txt` COLUMN this body's `hands` slot put it in
    /// (`sub_548020` -> `crate::logic::hold::weapon_class_of`) -- resolved during the same pass that
    /// resolves its clip pools, and kept because it is one of [`Self::can_run`]'s three inputs and
    /// the only one that is not otherwise recoverable from this struct. Nothing else in the loaded
    /// scene retains it: `PlacedCharacterInstance` keeps the resolved POOLS, not the column they
    /// came from, and the spawn-time `PlacedCharacter` this was derived from is consumed by
    /// [`load_population`].
    ///
    /// `None` for [`Section::Vehicles`]/[`Section::Traders`] and for any body whose species/skin
    /// failed to resolve -- the same population every other load-time field here is `None` for.
    pub weapon_class: Option<WeaponClass>,
    /// Путь `species/*.txt` этого тела (`people.txt`'s `animations` column, у
    /// торговца — его собственная колонка), снимком при загрузке — тем же приёмом, что
    /// [`Self::sight`]: `PeopleTables` сцену не переживает, а переразрешить пулы при смене
    /// оружейного класса ([`GameScene::reread_weapon_class`]) без пути файла нельзя.
    /// Пустая строка — тело, чья колонка не разрешилась вовсе (его класс и не меняется:
    /// [`Self::weapon_class`] у него `None`).
    pub animations: String,
    /// `(sight_radius, sight_angle_degrees_full)` off this body's own `people.txt`/`tech.txt`
    /// row -- a load-time snapshot of exactly the two columns
    /// [`crate::logic::vision::Spectator::new`] needs, kept here (rather than storing a whole
    /// [`crate::logic::people::PeopleTables`] on [`GameScene`] just to look this up live) for the
    /// same reason [`Self::movement`]/[`Self::walk_speed`] already are: this scene never keeps the
    /// table around after [`load_population`] returns. `None` for [`Section::Traders`] (no sight
    /// stats back a trader at all) or an unresolved `sys_name` -- see
    /// [`crate::logic::vision::spectator_for`]'s own doc for the matching lookup this mirrors.
    pub sight: Option<(f32, f32)>,
    /// This body's LIVE HP pool -- the `dword` the original keeps at `pool[+7]`
    /// (`crate::logic::health`'s own module doc, recon note `0x5142C0`: the pool is reached through
    /// `sub_516680(person) = *(person+19)`, and `sub_5142C0` is the ONLY writer, clamping every
    /// change to `0..=max`). [`crate::logic::health::Health::apply_delta`] is that same clamp; a
    /// future damage/healing task writes through it, not by touching `current`/`max` directly.
    ///
    /// Read straight off the SAME `people`/`tech` row [`Self::sight`] already reads (`health`
    /// column, `people::PersonInfo::health` / `people::TechInfo::health`) -- `Section::Traders`
    /// and an unresolved `sys_name` both fall through to `None`, matching every other per-species
    /// snapshot this struct already carries for exactly those two cases.
    ///
    /// Like [`Self::current_mp`], `None` here is a DIFFERENT statement from "this body has 0 HP" --
    /// it means "this port tracks no health for this body at all" (a trader has none to track; the
    /// original's own `sub_516680` would find no pool object either, since a trader is never a
    /// `GraphHuman`/`GraphTech`). A live `Some(health)` with `health.current == 0` is the real dead
    /// state [`crate::logic::health::Health::is_dead`] tests for; `None` is never that.
    ///
    /// Initialised at load to [`crate::logic::health::Health::full`] -- a freshly placed body
    /// appears whole (`current == max`), the same "no save/load exists yet" reasoning
    /// [`Self::current_mp`]'s own doc already gives for why nothing here starts partway spent.
    /// What this body actually carries, resolved ONCE at load through
    /// [`crate::logic::loadout::equip`] and made owning by [`crate::logic::carried::carry`].
    ///
    /// Before this the seven spawn columns were read for the animation class and then dropped with
    /// the rest of `PlacedCharacter`, so nothing in the running game could be fired, spent or
    /// stripped.
    pub inventory: crate::logic::death::Inventory<crate::logic::carried::Carried>,
    /// F5 ≙ the `+72` field of the body's STORAGE object -- `sub_516C40` reads it, `sub_51FC00`
    /// writes it (and raises notification `0x1F`), and it says WHERE this body's active item comes
    /// from.
    ///
    /// `sub_516A10`, "give me the active item", is the whole meaning of the flag
    /// [ВЫВ -- `docs/audit/recon-keyboard-bindings.md` §3.2 is Hex-Rays pseudocode throughout]:
    ///
    /// ```text
    /// if ( *(this + 7) + 8 != 4 || *(this + 18) != 1 )   // 18 dwords = +72 bytes
    ///     v3 = slots[3];                                  // slot 3, group 3 = the HANDS
    /// else
    ///     v3 = FastAccessStrategy(*(this + 71))->current();
    /// ```
    ///
    /// So `false` = the hands, `true` = the quick-access cursor
    /// ([`Self::fast_access_slot`]), which walks group `8` -- every slot but `0`, i.e. the
    /// backpack plus everything worn ([`crate::logic::death::Group::Everything`]).
    ///
    /// ⛔ **This is not an "inventory is open" flag**, however the port's own
    /// `SelectedBody::backpack_open` used to read: the `B` key flips exactly this and opens no
    /// screen at all ([ДИЗ] §3.1), and HUD button `13` (`sub_56B780`) reads as the same chain
    /// ([ВЫВ] §3.2).
    ///
    /// `false` at load: the original's storage object is freshly zeroed and nothing in the spawn
    /// path writes the field.
    pub fast_access: bool,
    /// F5 ≙ the cursor of `StrategyDetail::UsualFastAccessStrategy` (`*(storage + 71)`) -- which
    /// slot [`Self::fast_access`] `== true` reads the active item out of.
    ///
    /// Moved by `sub_56EFF0(hero, 0/1)`, which is what `[`/`]` and the two HUD arrows call, and
    /// which `sub_56DE20` refuses to run at all while [`Self::fast_access`] is down.
    ///
    /// `None` at load, and `None` means "the strategy is pointing at nothing yet", which this port
    /// reads as "no active item" -- see [`GameScene::active_item_slot`] for the two readings F5 had
    /// to make where the recon is silent.
    pub fast_access_slot: Option<usize>,
    /// 2026-08-14 (round 3): the prop kind the RENDERER was last told to draw for this body — the
    /// diff [`GameScene::render`] pushes [`crate::level::gpu::GpuLevel::set_character_held_kind_override`]
    /// off. Starts at the load-time `held_kind`, so a body whose active item is what it spawned
    /// holding never pushes anything at all.
    pub drawn_prop_kind: Option<usize>,
    /// «Эту фразу про оружие тело уже говорило» — четыре бита `sub_5805B0`
    /// ([`crate::logic::sound::weapon_voice`]), по одному на калибр.
    ///
    /// `[ДИЗ]` `sub_5805B0` взводит бит ПЕРЕД тем, как сказать (`this+4 |= маска`), и снимает его
    /// только вместе с объектом — а `this` там `HumanSoundStrategy`, наблюдатель озвучки ТЕЛА.
    /// Значит «один раз» — один раз на время жизни тела на карте. У порта это ровно жизнь
    /// [`PopulationPlacement`]: расстановка пересобирается на каждой загрузке уровня.
    /// ⚠️ `[ВЫВ]` Переживает ли бит переход между картами в оригинале — не установлено
    pub said_weapon_voices: u8,
    /// The `accuracy` column of this body's own `people.txt` row -- the shooter term of the
    /// accuracy formula. Cached for the same reason [`Self::sight`] is: the table does not outlive
    /// the load. `None` for a vehicle or a trader.
    pub accuracy: Option<f32>,
    /// M11-fix wave 3: the `strength` and `dexterity` columns of the same `people.txt` row, cached
    /// alongside [`Self::accuracy`] and for the same reason -- the tables do not outlive the load,
    /// and the grenade throw needs both ([`crate::logic::grenade`]: `strength` bounds the reach,
    /// `dexterity` narrows the scatter).
    ///
    /// ⚠️ **The port reads the BASE columns and nothing else.** The original's own getters are
    /// `sub_516760` for strength -- `pool[+11] + pool[+21]`, a base PLUS a live modifier -- and
    /// `sub_581860` for dexterity, which is the bare `pool[+13]` with no modifier at all. This port
    /// keeps no live stat pool ([`Self::stat_penalties`]' own doc: the wound penalty exists and is
    /// subtracted from nothing), so the modifier summand is unavailable, not ignored. When a live
    /// pool appears, the strength half gains a term and the dexterity half does not.
    ///
    /// `None` for a vehicle or a trader, the same population every other `people.txt` snapshot here
    /// is `None` for.
    pub strength: Option<i32>,
    /// See [`Self::strength`] -- read from the same row, `sub_581860`'s own bare column.
    pub dexterity: Option<i32>,
    /// п.24 аудита (§D-хвост): ЗАПИСАННЫЕ базы точности и ловкости — то, от чего
    /// `sub_526BE0` пересчитывает живые каналы A[10]/A[13] при каждой смене ОЗ
    /// (`[ДИЗ 0x526C30]` читает запись, `[ДИЗ 0x526C43]` множит на долю здоровья).
    /// Сами каналы — [`Self::accuracy`]/[`Self::dexterity`]: раны их СНИЖАЮТ, лечение
    /// возвращает, полное здоровье ставит ровно запись.
    ///
    /// `0` там, где нет строки `people.txt` (техника/торговец) — резак таких не трогает.
    pub record_accuracy: i32,
    /// См. [`Self::record_accuracy`] — база ловкости (запись `people.txt`).
    pub record_dexterity: i32,
    /// `reaction` и `mechanics` того же ряда `people.txt`, снятые здесь по той же
    /// причине, что и соседи: таблицы не переживают загрузку.
    ///
    /// Заведены под ЛЕВУЮ колонку листа персонажа: `sub_58AD60` берёт восемь чисел у слота 3
    /// менеджера повышения и раскладывает их по виджетам `strength dexterity reaction accuracy
    /// wisdom mechanics sight health` [ДИЗ `0x58AD60`, порядок индексов 0..7 — порядок присваиваний
    /// в кадре, `sub_46D580` читает их полями `a2[6]`..`a2[12]` и `a2[18]`].
    ///
    /// ⚠️ **Это уточняет `docs/audit/recon-stats-experience-and-events.md` §1.4**, где индексы `2` и
    /// `7` были помечены «реакция или зрение — не установлено», а `6` предположительно здоровьем
    /// ([ВЫВ]). Экран расставляет их однозначно: `2` = реакция, `6` = зрение (единственный
    /// float-геттер — и `sight_radius` в `people.txt` как раз дробный), `7` = здоровье.
    ///
    /// `None` для машины и торговца — та же населённость, что у всех соседних снимков.
    pub reaction: Option<i32>,
    /// См. [`Self::reaction`] — тот же ряд, колонка `mechanics` (индекс `5`, «вождение»).
    pub mechanics: Option<i32>,
    /// The three resistance columns of the same row. Zero for a body no row backs -- which
    /// is what an unresisted hit means, not a placeholder.
    pub resistances: crate::logic::damage::Resistances,
    pub health: Option<crate::logic::health::Health>,
    /// Опыт, уровень, свободные очки и мораль живого тела ≙ блок A
    /// (`sub_516680`: `+0x10`/`+0x14`/`+0x18`/`+0x24`).
    ///
    /// Только у людей: раздача опыта фильтрует kind `0x100` (`[ДИЗ 0x52687C: push 0x100]`),
    /// а штраф смерти у техники не срабатывает (`sub_5274C0` выходит при непустом слоте 7).
    /// Начальные значения и правила — [`crate::logic::experience::Experience`].
    pub experience: Option<crate::logic::experience::Experience>,
    /// Сколько опыта стоит смерть этого тела — колонка `experience` его строки
    /// `people.txt` (`[HumanInfo+0x30]`, геттер `sub_581850`) для человека или
    /// `expirience_for_kill` строки `tech.txt` (геттер `sub_516430`) для техники; снимок при
    /// загрузке по той же причине, что [`Self::tech_weapon`] — таблицы не переживают загрузку.
    ///
    /// У оригинала величину берёт `sub_50F7F0` (`слот 5 -> человек / слот 7 -> техника`) и
    /// передаёт в `sub_526770`, ЕСЛИ сторона убийцы равна 4.
    pub exp_for_kill: i32,
    /// Колонка `fibre` строки человека — доля в штрафе морали при смерти
    /// `trunc((1 − fibre) × (−40))` (`sub_5274C0`, читатель `sub_537F90` =
    /// `[identity+0x70]`; колонка связана с полем `[ДИЗ 0x519D93..0x519D9D]`). Снимок —
    /// причина та же, что у [`Self::exp_for_kill`]. 0.0 у не-людей: штраф им не вычисляется.
    pub fibre: f32,
    /// Колонка `levelup_rise` строки человека — очки характеристик за один
    /// уровень (`sub_527530`, множитель `[identity+0x38]`, `[ДИЗ 0x519D15..0x519D4F]`).
    /// Снимок — причина та же. 0 у не-людей: опыт им и так не начисляется.
    pub levelup_rise: i32,
    /// Which faction of `alignment.txt` this body fights for.
    ///
    /// Resolved at load through the chain the data itself spells out: the spawn row's `label`
    /// selects a `Scripts/Spawn/ai.txt` row, and that row's `subteam` is an `alignment.txt` key.
    /// Proved by data: all 51 distinct `label` values across the shipped spawn tables resolve in
    /// `ai.txt`, and every non-`none` `subteam` there (`police`, `army`, `s_service`, ...) is a
    /// subteam `alignment.txt` declares.
    ///
    /// **Это имя — СНИМОК данных расстановки, а не сторона.** Единственный писатель
    /// контекста подкоманды у оригинала — цепочка расстановки (`[ПСК 0x5526E0:130..143]`:
    /// колонка `subteam` из `ai.txt`, `none`/пусто контекста не создают, ворот по стороне нет),
    /// а смена стороны контекст уничтожает (`[ДИЗ 0x528979] sub_5287F0 → sub_51F9E0(e,0)`).
    /// Поэтому тело стороны игрока несёт здесь ПУСТО: все восемь шипнутых строк `team=player`
    /// (`h_house`, `cybercenter` ×3, `prison` ×3, `h_sandbox`) стоят с `label some_label` →
    /// `ai.txt none` [ДАН], а завербованные/взломанные проходят
    /// через дверь, контекст стирающую. Во враждебности сторона `4` узнаётся не по этому полю,
    /// а по литералу `"player"` со стека `sub_5767A0` ([`Self::hostile_between`],
    /// [`alignment::PLAYER_FACTION`]).
    ///
    /// Empty for a body with no faction at all -- civilians, whose `ai.txt` rows say `none` and
    /// whom `alignment.txt` never mentions. An empty subteam is nobody's enemy.
    pub subteam: String,
    /// **`R7`: колонка `type` файла `people.txt`** — снимок строки тела, `None` для техники и
    /// торговцев (их в `people.txt` нет вовсе).
    ///
    /// Читает её ровно одно место — [`GameScene::recompute_alert_stances`]: `sub_528D60` начинается
    /// со сторожа `прототип+0x1A8 == 3`, а тройка — это `civilian`
    /// (`[ПСК 0x5134B0]`: `none 0`, `hero 1`, `enemy 2`, `civilian 3`, `antihero 4`,
    /// `questholder 5`).
    ///
    /// ⚠️ У [`crate::logic::people::PersonRole`] шестого значения (`questholder`) нет — в 166
    /// шипнутых строках оно не встречается и уходит в `Unknown`. Здесь это ненаблюдаемо: сторож
    /// сравнивает ровно с тройкой.
    pub role: Option<crate::logic::people::PersonRole>,
    /// The behaviour its `ai.txt` row names (`patrol`, `fixed`, `randomNPC(4)`,...).
    ///
    /// ⚠️ Carried, logged and NOT yet acted on: [`crate::logic::ai_turn`] runs ONE leaf shape for
    /// every body, because the six state bodies that would tell `patrol` from `fixed` are unread
    /// (recon note `0x59CCE0`). Wiring a behaviour to a different node needs those, not this field.
    pub behaviour: crate::logic::ai_table::Behaviour,
    /// The `morale` column of this body's own `people.txt` row -- the only input the panic
    /// table reads (`crate::logic::panic`). `None` for a vehicle or a trader.
    pub morale: Option<i32>,
    /// This body's own panic state and how long it stays -- one selector per body, the way
    /// the original gives each `PanicBehaviour` its own.
    pub panic: crate::logic::panic::PanicSelector,
    /// M11: "в меня стреляли" -- the cell the shooter stood on, or `None` for a body nobody has
    /// shot at since its node last looked.
    ///
    /// The original keeps this on the NODE (`AssaultEnemyNode+60/+64`, with the flag byte at `+68`)
    /// and it is written by `sub_5A44A0`, reached through the node's own damage listener. This port
    /// keeps it on the BODY because the damage path is the only place that knows the geometry the
    /// writer tests, and the node's state gate (`2 <= state <= 4` refuses the write) is applied by
    /// [`crate::logic::ai_turn::AiSide`], which is the only place that can see the state.
    ///
    /// Read by nothing but an assault node: `FixedEnemyNode` has no reaction to being shot at.
    pub shot_at_from: Option<usize>,
    /// M11: "мне сообщили о враге" -- the cell an ally within `22.0` units last reported an enemy
    /// on. The original's `AssaultEnemyNode+48` (the reported entity) plus `+52/+56` (its cell).
    ///
    /// `sub_5A5460`, the vtable slot the alert calls, keeps the CLOSEST report: with one already
    /// stored it compares `dist(me, stored)` against `dist(me, new)` and replaces only when the new
    /// one is nearer. [`GameScene::alert_allies`] reproduces that comparison.
    pub reported_enemy_at: Option<usize>,
    /// хвост: КТО сообщил — сущность-союзник, чей доклад лежит в
    /// [`Self::reported_enemy_at`]. У оригинала это само поле `+48` узла: непустой номер =
    /// и «доклад ждёт», и «вот кто принёс»; пишет `sub_5A5460` (слот 9 — ближайший доклад).
    /// Порт держит флаг и клетку в [`Self::reported_enemy_at`], поэтому репортёр рядом.
    ///
    /// Нужен для события 3 (`sub_5A4650`): репортёр умер → его доклад снят целиком — см.
    /// [`crate::logic::ai_turn::AiWorld::forget_dead_report`].
    pub reported_enemy_reporter: Option<usize>,
    /// M12 (P1-12): the `CheckPoints` object of this body's `CivilianNode` -- the ONE point it is
    /// currently walking to, with the heading to end up in when it gets there.
    ///
    /// The original hangs the object off the node (`+28`) and the node off the behaviour tree;
    /// this port keeps it on the body for the same reason [`Self::shot_at_from`] lives here -- the
    /// draw needs the grid and the level's own generator, and the node has neither.
    ///
    /// `None` until the node first asks, which is the engine's own "the circle has not been walked
    /// yet"; [`GameScene::civilian_point`] draws on the spot rather than reporting failure.
    pub civilian_point: Option<crate::logic::checkpoints::CheckPoint>,
    /// M12 (P1-12): event `5` of `CivilianNode`'s observer (`sub_59AD60` -> `sub_598AB0`) --
    /// **the only sense a civilian has**, waiting to be handed to the node.
    ///
    /// A civilian notices nothing else: not a neighbour dying, not an enemy walking past, not
    /// another node's alarm. `sub_59AD60` decodes exactly two event ids, and the other one (`6`,
    /// a noise within `10.0` units) makes it start TALKING and nothing more, which this port has
    /// no subsystem for. So this field is the whole input surface, and the temptation to give a
    /// civilian eyes has to be resisted here rather than argued about later.
    pub civilian_hit: Option<ai_node::CivilianAttacker>,
    /// M11-fix: which of the three fire modes this body's NEXT shot uses -- the state the
    /// original's `GameFormDetail::WeaponSelector` buttons (`Switch2Aimshot`/`Switch2Snapshot`/
    /// `Switch2Autoshot`) write, and `sub_516640` (`*(this + 21)`) reads back for
    /// `sub_537FF0`'s burst branch (`mode == 2`).
    ///
    /// Per BODY rather than per scene because that is where the original keeps it: `sub_5BA9C0`
    /// reads the mode off the shooting entity, not off the interface. [`accuracy::FireMode::Aimed`]
    /// at load -- `sub_5B9E60` copies whatever the entity already carries and nothing in the load
    /// path writes a mode, so the port starts every body on the mode its own key toggle starts
    /// from.
    ///
    /// Before this field existed, [`GameScene::fire_between`] passed the literal
    /// `accuracy::FireMode::Aimed`, so the snap and burst multipliers
    /// ([`crate::logic::accuracy::FireMode`]) and their separate prices
    /// ([`crate::logic::shot::mp_cost`]) were unreachable in the running game
    /// (`docs/audit/m6-combat.md` F4).
    pub fire_mode: accuracy::FireMode,
    /// M11-fix: the five stat penalties this body's wounds have accumulated -- `sub_526B50`'s
    /// `pool+23..+27`, driven through [`crate::logic::treatment::StatPenalties::after_health_change`]
    /// on EVERY change to [`Self::health`].
    ///
    /// ⚠️ **Nothing subtracts it from a stat yet**, exactly as
    /// [`crate::logic::treatment`]'s own module doc says: this port recomputes no live stat from
    /// anywhere, so there is no consumer to feed. What this field closes is the other half of the
    /// audit's finding (`docs/audit/m6-combat.md` F3) -- the penalty now EXISTS in a running game
    /// and moves with the body's health, instead of being a formula only its own unit tests ever
    /// called.
    pub stat_penalties: crate::logic::treatment::StatPenalties,
    /// ≙ счётчик шагов сквозь опасную зону на стратегии тела — `strategy[+88]`
    /// ([ДИЗ] `sub_5BF2B0`: `sub_470F70 + 1` → `sub_471FA0`, проверка `counter % 5 == 0`).
    /// Считается ЗА ВСЮ ЖИЗНЬ тела (не за один маршрут): каждый ВОШЕДШИЙ шаг на горящую
    /// клетку инкрементирует, КАЖДЫЙ ПЯТЫЙ наносит урон `amount` типом flame
    /// ([`GameScene::scorch_walker_on_fire`]).
    pub fire_steps: u32,
    /// M11-fix: `sub_582180`'s closing branch, once this body has died and been emptied --
    /// [`crate::logic::death::corpse_fate`]. `None` while it is alive, and `None` is also what a
    /// body this port tracks no health for keeps forever.
    ///
    /// This is the "the body is dead and empty" state [`GameScene::retire_dead_body`]'s own doc
    /// asks for: the inventory is gone into [`GameScene::world_drops`] and the fate says whether
    /// the original would have left a corpse standing there at all.
    ///
    /// It is also the idempotence guard: a body is stripped exactly once, however many times
    /// something notices it is dead.
    ///
    /// **`R4c`: у тела с СОГЛАСИВШЕЙСЯ стратегией гибели этого поля больше никто не увидит** —
    /// смерть снимает запись целиком (`[ДИЗ 0x518C28..0x518C63]`), и вместе с ней исчезает и это
    /// поле. Прежняя оговорка «номер сущности при этом остаётся» была правдой ровно про порт до
    /// `R4c`; у оригинала номер освобождается сразу и достаётся следующему созданному телу.
    /// Живым сторожем поле остаётся для стратегии, которая отдавать слот ОТКАЗАЛАСЬ
    /// ([`crate::logic::death::DeathStrategy::FeralCar`]): такая сущность после гибели лежит в
    /// реестре дальше, и второе замечание её смерти обязано ничего не делать.
    pub corpse: Option<crate::logic::death::CorpseFate>,
    /// The body's biography — what `HeroInfoScreen`'s `content` textbox shows.
    pub description: String,
    /// **E1: отображаемое имя** — то, что даёт `sub_52B5B0` и что `sub_550FB0` ставит перед
    /// `": "` в строке реплики.
    ///
    /// Снимок, как и [`Self::sight`]/[`Self::movement`], и по той же причине: сцена не держит
    /// [`crate::logic::people::PeopleTables`] после загрузки. Значение уже локализовано
    /// ([`crate::logic::people::PeopleTables::localize`]), то есть это `people.<sys_name>.name` /
    /// `tech.<sys_name>.name` из `locale2.txt`, а НЕ колонка `name` таблицы: они расходятся на 210
    /// из 316 шипнутых строк. Пусто там, где пуст ключ overlay'я — четыре шипнутые строки, и
    /// оригинал их тоже показывает без имени.
    pub display_name: String,
}

impl PopulationPlacement {
    /// **Is this body out of the game** — то есть мертво.
    ///
    /// The one predicate every "may this body still act / may anything still act on it" check goes
    /// through, in both of its spellings: this one, for a caller that already holds the placement,
    /// and [`GameScene::is_gone`], for a caller that holds an index. Before C2 the same question
    /// was spelled `health.is_some_and(Health::is_dead)` in ten places and
    /// `GameScene::is_dead(index)` in fifteen more, and a second reason for a body to be gone had
    /// nowhere to be added.
    ///
    /// **`R4a2`: второй причины больше нет, и это не упрощение, а перенос.** Ею было
    /// `disappear(X)`, и тело помечалось флагом `vanished` вместо удаления только потому, что
    /// у порта тело лежало во втором хранилище, из которого его нечем было убрать. `[ПСК 0x51F590]`
    /// у движка удаление из реестра ЕСТЬ уничтожение объекта: слот обнуляется
    /// (`[ДИЗ 0x51F5C2]`), и следом идёт удаляющий деструктор (`[ДИЗ 0x51F5CD: call [eax]]`);
    /// «отцепить, но оставить жить» там не существует. Тело живёт теперь в самой записи ([`Body`]),
    /// исчезновение снимает её целиком, и спрашивать «а не исчезло ли оно» стало не у кого — такого
    /// тела просто нет.
    ///
    /// `false` for a body this port tracks no health for at all (a vehicle whose `tech.txt`
    /// row did not resolve) — that is a DIFFERENT statement from "at zero HP"
    /// ([`Self::health`]'s own doc), and treating it as gone would take every vehicle out of
    /// the game. Торговец с `KDR-138`/баг28 пула больше не лишен ([`TRADER_HEALTH`]): он
    /// «уходит» по общему правилу, как только пул опустеет — так же, как человек.
    #[must_use]
    pub fn is_gone(&self) -> bool {
        self.health.is_some_and(|health| health.is_dead())
    }

    /// **≙ `sub_516CD0(A, type, amount)`** — писатель канала `A` по типу
    /// эффекта импланта. Ровно переключатель оригинала: голое `+=`, БЕЗ клампа суммы и БЕЗ
    /// проверки `status` (контракт: «в этом методе нет clamp суммы и нет проверки строкового
    /// `status == always`»). Сопротивленческие каналы идут в [`Self::resistances`] — у порта
    /// это хранимая СУММА «база + ношеное» (геттеры оригинала тоже читают сумму
    /// `A[15]+A[23]`…), так что дельта писателя ложится поверх.
    ///
    /// ⛔ Вызывается один раз НА УСТАНОВКУ ([`GameScene::apply_implant_writer`] ≙
    /// `sub_516F50`, group = 6, kind = 8) — обратного писателя у корпуса нет («среди прямых
    /// вызывающих `sub_516CD0` найден только `sub_516F50`»): снятие/вытеснение импланта
    /// бонус НЕ откатывает, и «пересчитать всё по надетому» поверх живых каналов нельзя.
    pub fn receive_implant_bonus(
        &mut self,
        channel: crate::logic::implants::EffectChannel,
        amount: i32,
    ) {
        use crate::logic::implants::EffectChannel;
        match channel {
            EffectChannel::Sight => self.sight_bonus += amount as f32,
            EffectChannel::Wisdom => self.wisdom_bonus += amount,
            EffectChannel::Regeneration => self.regeneration += amount,
            EffectChannel::Strength => self.strength_bonus += amount,
            EffectChannel::Reaction => self.reaction_bonus += amount,
            EffectChannel::Accuracy => self.accuracy_bonus += amount,
            EffectChannel::Shock => self.resistances.shock += amount,
            EffectChannel::Flame => self.resistances.flame += amount,
            EffectChannel::Electric => self.resistances.electric += amount,
        }
    }

    /// Действующий канал точности оригинала — `A[10] + A[20]`
    /// (база `people.txt` плюс писаный `sub_516CD0` type 5 бонус) минус ДОЛГ за бег
    /// `H[68]` (D19/P4: `sub_518C80` снимает штраф этим же писателем, каким начало хода
    /// возвращает). Это значение читают и лист персонажа ([`hero_trait_values`]), и выстрел
    /// ([`GameScene::fire_between`]'s `unit_accuracy`): один канал, не два расчёта.
    ///
    /// Клампы `sub_518C80` («боевой режим и ограничения») здесь недостижимы и потому не
    /// моделируются: штраф зажат действующей точностью в момент списания (`d = min(...,
    /// эффективная_точность)`, слот 1 `sub_5C0720`), а восстановление возвращает ровно
    /// снятое — канал живёт в `0..=база+бонус` сам собой.
    #[must_use]
    pub fn effective_accuracy(&self) -> f32 {
        self.accuracy.unwrap_or(0.0) + self.accuracy_bonus as f32 - self.run_accuracy_debt as f32
    }

    /// The root-motion speed of the clip this body would ACTUALLY play if sent walking right
    /// now -- picked by BOTH live posture axes, `(stance, gait)`, out of the four measurements this
    /// struct carries. There is no speed constant and no run/crouch multiplier anywhere in the
    /// original: `sub_44E1C0` derives every speed from the clip that is playing, so the port
    /// measures each of the four cells' first clip and reads the right one here
    /// ([`Self::run_speed`]'s own doc).
    ///
    /// The within-stance `run -> walk` fallback is belt-and-braces, not a reachable path: a body is
    /// only ever put into [`crate::logic::movepoints::Gait::Run`] when its CURRENT stance's `Run`
    /// cell resolved a clip ([`Self::can_run`], recomputed per stance), which is the same condition
    /// the matching speed being `Some` is derived from.
    ///
    /// # The crouch -> stand fallback IS reachable, and exists so crouching cannot immobilise a body
    ///
    /// A shipped species may leave its whole `Sit` block blank, or leave just the ONE
    /// `Sit`/`<class>`/`Walk` cell a given body sits in blank, in which case
    /// [`Self::crouch_walk_speed`] is `None` and this method used to return `None` outright — and
    /// [`GameScene::start_move_to_cursor`] refuses to route a body it has no speed for. **Crouching
    /// would then freeze the body where it stands**, which the original never does: the crouch path
    /// never looks at a clip at all (`crate::logic::movepoints::can_crouch`'s own doc), movement
    /// while crouched is allowed with no separate gate anywhere (recon note `0x527930`), and this
    /// port already states in two places that a blank `Sit` block is a RENDER fallback and never a
    /// tactical veto ([`resolve_stance_pools`]'s doc). Falling back to the STANDING cell's measured
    /// speed keeps that promise: the body crouches, pays its 7 MP, pays the doubled per-hex price,
    /// and still walks — at its standing rate.
    ///
    /// Measured over all 32 shipped maps: **31 of the 718 routable placed `Section::People` bodies
    /// take this fallback** — 25 `prostitute.txt`/`Freehands` and 6 `space.txt`/`Cannon`, spread
    /// over 11 maps (`redhot` alone has 11). The residual divergence is cosmetic and recorded in
    /// `oracle/KNOWN_DIVERGENCES.md`: those bodies play a standing IDLE while they travel, because
    /// `SkinPass`'s own empty-pool fallback resolves an empty `Walk` pool to `Stay`.
    #[must_use]
    pub fn move_speed(&self) -> Option<f32> {
        let (walk, run) = if self.stance.is_crouching() {
            (
                self.crouch_walk_speed.or(self.walk_speed),
                self.crouch_run_speed.or(self.run_speed),
            )
        } else {
            (self.walk_speed, self.run_speed)
        };
        match self.gait {
            movepoints::Gait::Run => run.or(walk),
            movepoints::Gait::Walk => walk,
        }
    }

    /// `sub_514AF0` (`canCrouch`) for this body -- the scuba check and nothing else
    /// ([`crate::logic::movepoints::can_crouch`]'s own doc on why it is not `can_run` with terms
    /// switched off). This is the `enabled` state of the original's own `game.button.sit`.
    #[must_use]
    pub fn can_crouch(&self) -> bool {
        movepoints::can_crouch(self.wears_scuba)
    }

    /// [`crate::logic::movepoints::can_run`] re-evaluated for `stance` -- the SAME three
    /// terms as at load, with the clip-count one read out of [`Self::run_clips_by_stance`] for the
    /// stance in question rather than for the one this body happens to be in.
    /// [`GameScene::set_stance`] writes the result into [`Self::can_run`].
    #[must_use]
    pub(in crate::level::scene) fn can_run_in(&self, stance: movepoints::Stance) -> bool {
        let run_clips = self.run_clips_by_stance[usize::from(stance.is_crouching())];
        // `weapon_class` is `None` only for a body this port resolved no species/skin for at all,
        // which is also a body whose `run_clips_by_stance` is `[0, 0]` -- so the verdict is `false`
        // either way and the fallback never decides anything on its own.
        let class = self.weapon_class.unwrap_or(hold::EMPTY_HANDS_CLASS);
        movepoints::can_run(self.wears_scuba, class, run_clips)
    }
}
