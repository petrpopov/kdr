//! Расстановка тел: `PopulationPlacement` — запись о размещённом теле (общий вид для логики и тестов).

use crate::logic::people::TechDamage;
use crate::logic::spawn::Section;
use crate::logic::{accuracy, ai_node, hold, movepoints};
use crate::model::species::WeaponClass;
use serde::{Deserialize, Serialize};

/// Тело, расставленное `crate::level::scene::load_population`, сведённое к тому, что нужно отладочному оверлею и выбору (поиск по гексу, фильтр по команде/секции); см. [`crate::level::scene::GameScene::bodies`].
/// Сверх `hex`/`team`/`section` несёт [`Self::position`], [`Self::sys_name`], [`Self::record`]: диагностика `crate::level::scene::GameScene::select` печатает `sys_name`/`record`/позицию тела, а кандидатам [`crate::logic::pick::pick_ray`] нужна позиция цилиндра —
/// дешевле нести здесь, чем выводить из [`Self::hex`] или тянуть второй параллельный список.
/// Serde: размещение ЕСТЬ нагрузка куска `logic_entities` сейва («пишем все живые записи», поля плоские); рендер-кэши и шина лежат на [`crate::level::scene::Body`] и в файл не идут.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PopulationPlacement {
    /// Индекс в [`crate::logic::grid::Grid::hexes`] уровня.
    pub hex: usize,
    /// `view_bone` тела — кость, на которой едет камера «из глаз» ([`crate::logic::people::PersonInfo::view_bone`]): `Bip01 Head` у 164 из 166 строк `people.txt`, `Bip02 Head` у одной, `Bone09` у одной, пусто у четырёх.
    /// Пусто — камера не цепляется, как у оригинала: `sub_4B7C10` сбрасывает стратегию, когда `sub_444E70(mesh, name)` кости не находит.
    pub view_bone: String,
    /// `shot_bone` строки `people.txt`/`tech.txt` — кости, из которых цель отдаёт точку прицеливания ([`crate::logic::people::PersonInfo::shot_bones`]); порядок значим: пуля берёт ПЕРВУЮ, к которой есть линия стрельбы {ПСК sub_5BDB10: перебор `sub_546AA0(тело, i)` до первого `sub_5B9540 != 0`}.
    /// Снимок при загрузке (таблицы не переживают сборку населения). Пусто у ворот и у строк без колонки — тогда прицел на высоте глаз.
    pub shot_bones: Vec<String>,
    /// Кость дульного среза МАШИНЫ: `Bone one` её строки `vehicle.txt` {ПСК sub_444DC0: слот 5 `Vehicle` берёт имя кости с `this+236`, второе имя — через флаг `this+248`}; пусто у человека — у него кость зашита (`Bip01 R Hand`, [`crate::model::attachment::HELD_ITEM_BONE`]).
    pub muzzle_bone: String,
    /// Тело — машина из `tech.txt`, а не человек из `people.txt`. Инвентаря у машины нет, обычная проверка «оружие в руках» для неё `false` (иначе пять машин `r4` шли бы в погоню за оружием, которой нет в их классе узла).
    pub is_vehicle: bool,
    /// Встроенное орудие машины в виде, который читает конвейер выстрела ([`crate::logic::people::TechInfo::as_weapon`]). `None` у человека и у строки без оружия (`armored_vechicle`: нули в колонках урона, дальности, точности).
    pub tech_weapon: Option<crate::logic::items::WeaponInfo>,
    /// `hit_effect` орудия той же машины — частица там, где ложится её выстрел, из её строки `tech.txt`.
    /// Рядом с [`Self::tech_weapon`], а не внутри: [`crate::logic::items::WeaponInfo`] зеркалит `weapons.txt`, где колонки `hit_effect` нет (поставочный заголовок несёт только `flash_effect_name`).
    /// Пусто у человека (эффект на ПАТРОНЕ, [`crate::logic::items::AmmoInfo::hit_effect`], читается вживую) и у 47 безоружных строк `tech.txt`.
    pub tech_hit_effect: String,
    /// `trace_effect` орудия той же машины — трассер между дулом и точкой удара (`trace_lightning` у дрона, `trace_fat_orange` у паука); пара к [`Self::tech_hit_effect`] с той же строки `tech.txt`. Пусто у человека (трассер на ПАТРОНЕ) и у безоружных строк.
    pub tech_trace_effect: String,
    /// `tech.txt`, `death_effect` — система, которую `VehicleDeathStrategy` (`sub_5824F0`) играет масштабом `1.8` в точке погибшей машины ({ДАН} `patrol_drone` → `hit_small_explosion`, `cyber_spider` → `hit_large_g_explosion`, `mini_bus` → `hit_huge_g_explosion`).
    /// Снимок при загрузке, как [`Self::tech_hit_effect`] ([`crate::logic::people::PeopleTables`] не переживает сборку населения). Пусто у человека.
    pub tech_death_effect: String,
    /// `tech.txt`, `death_damage` — урон по площади при гибели техники: `sub_585100` (`EntityDamagerImp` слот 1) при бите `0x20` берёт пару «количество, тип» и `death_radius` и проводит НАСТОЯЩИЙ взрыв (`sub_430BD0`).
    /// `TechDamage::default()` (0, None) у человека и у строк без урона.
    pub tech_death_damage: TechDamage,
    /// `tech.txt`, `death_radius` — радиус того взрыва; `0.0` у человека.
    pub tech_death_radius: f32,
    /// Сколько колец клеток ВОКРУГ [`Self::hex`] тело тоже занимает: [`crate::logic::people::TechSize::occupied_rings`] строки `tech.txt`, `0` у человека (человеческая ветка посетителя занятости размер не ставит, `0x55D210`).
    /// Питает [`crate::logic::hex::footprint`] везде, где спрашивают «какие клетки заняты»: `crate::level::scene::GameScene::occupancy_by_hex` и занятый набор спавнера (иначе две `large` `armored_vechicle` на соседних гексах прошивали друг друга моделями).
    pub footprint_rings: usize,
    /// Гекс, на который тело РАССТАВЛЕНО, при ходьбе не меняется: круг блуждания гражданского рисуется вокруг него (`CircleCheckPoints` снимает позицию один раз в `sub_5221F0`).
    pub spawn_hex: usize,
    /// Курс при расстановке — «исходное направление» FixedTech в `sub_5A8910` (`+40` узла: куда возврат-НАПРАВЛЕНИЕ разворачивает машину). Узлового поля у порта нет — снимок, как [`PopulationPlacement::spawn_hex`].
    pub spawn_facing_degrees: f32,
    pub team: String,
    pub section: Section,
    /// [`crate::logic::spawn_runtime::PlacedCharacter::position`] (= `Grid::hexes[hex].center`) как есть: покурсорному пикеру ([`crate::logic::pick::pick_ray`]) не нужен `&Grid` ради списка кандидатов.
    pub position: [f32; 3],
    /// Значение `PlacedCharacterInstance::facing_degrees` этого тела — копия [`crate::logic::spawn_runtime::PlacedCharacter::facing_degrees`], чтобы `crate::level::scene::GameScene::start_move_to_cursor` считал курс разворота перед ходьбой ([`crate::logic::movement::MovingBody::start`]) без пересчёта.
    /// В хранимой конвенции ([`crate::logic::facing`]): `RotZ(facing_degrees)` — мировой трансформ тела, а куда оно СМОТРИТ, даёт [`crate::logic::facing::forward`], не сам угол.
    pub facing_degrees: f32,
    /// [`crate::logic::spawn_runtime::PlacedCharacter::person`] — `sys_name`, из которого создано тело.
    pub sys_name: String,
    /// [`crate::logic::spawn_runtime::PlacedCharacter::record`] — 1-based номер записи спавн-таблицы (тела строки с `quantity > 1` делят его).
    pub record: usize,
    /// `SpawnEntry::label` строки расстановки — снимок при загрузке: таблицы не переживают загрузку, а смерть (`Self::respawner_hears_a_death`) ищет счётчик записи по ключу `(people, label, zone)`. Пусто у тела отряда ([`crate::logic::squad::land`], `record == 0`).
    pub label: String,
    /// `SpawnEntry::zone` той же строки — третий столбец ключа счётчика ([`Self::label`]).
    pub spawn_zone: String,
    /// Столбец `wisdom` из `people.txt`, снимок при загрузке: таблицы закрываются после сборки населения. С ним `sub_566F50` сравнивает `usewisdom` через `sub_516C50(sub_516680(person))` = `*(params + 32) + *(params + 72)`.
    /// Здесь ТОЛЬКО первое слагаемое (у `sub_516760` силы форма та же: `base + base + 40`); второе — бонус снаряжения ([`Self::wisdom_bonus`], [`crate::logic::hack::wisdom_eff`] = тот же `sub_516C50`: `mov eax, [ecx+0x48]; add eax, [ecx+0x20]`, голден-таблица). `0` у машины.
    /// ДОЛГ: путь ДВЕРЕЙ по-прежнему читает одну базу — смена того, что сравнивает `sub_566F50`, меняет поведение поставочной проверенной механики и требует отдельного замера.
    pub wisdom: i32,
    /// Второе слагаемое `sub_516C50`: что надетое добавляет к мудрости ([`crate::logic::implants::Bonuses::wisdom`], строки `basic_effect_type = wisdom` в `equipment.txt`); снимок при загрузке из тех же `worn`-бонусов, что [`Self::resistances`]. `0` у машины и торговца.
    pub wisdom_bonus: i32,
    /// ≙ `A[20]` — живой бонус точности, `sub_516CD0` type 5 (`A[20] += amount`): второе слагаемое действующего канала (`A[10] + A[20]`), его читают лист персонажа ([`crate::level::scene::hero_trait_values`]) и выстрел (`crate::level::scene::GameScene::fire_between`, `unit_accuracy`).
    /// Стартует с надетого (`worn`), растёт при установке импланта.
    pub accuracy_bonus: i32,
    /// ≙ `H[68]` — ДОЛГ точности за бег: слот 1 `DecAccuracyDrv` (`sub_5C0720`) на завершении бегового движения снимает с канала `A[10]` (`sub_518C80`) и кладёт ту же сумму в накопитель восстановления (`sub_514120`, контракт §2.1).
    /// Штраф живёт В КАНАЛЕ: действующая точность — [`Self::effective_accuracy`] = база + бонус − долг (читают выстрел и лист, [`crate::level::scene::hero_trait_values`]). Начало хода (`sub_530710`, §2.2 шаг 2) снимает с канала ДО `accuracy_per_turn` за ход (`unit_inv.txt`, образ 20; [`crate::logic::unit_inv::UnitInvExtra::accuracy_per_turn`]), остаток переходит на следующие ходы.
    /// Один знак вместо «12 очередей по три значения» (`sub_51FED0`): электрическое происхождение очередей (`sub_514350`) не переносилось, долг бега честно описывается одним числом.
    pub run_accuracy_debt: i32,
    /// ≙ `A[21]` — живой бонус силы, `sub_516CD0` type 3; второе слагаемое `sub_516760` (`A[11] + A[21]`), читает лист. Старт с `worn`, рост при установке.
    pub strength_bonus: i32,
    /// ≙ `A[22]` — живой бонус реакции, `sub_516CD0` type 4; лист.
    pub reaction_bonus: i32,
    /// ≙ `A[19]` — НАКОПЛЕННАЯ РЕГЕНЕРАЦИЯ, не «бонус к максимуму HP»: `sub_516CD0` type 2 (`A[19] += amount`); читает конец `sub_530710` — начало хода лечит на это значение через общий кламп (контракт §1.2).
    /// Старт с `worn.health` (метаболизм/авто-аптечка спавна), рост при установке health-импланта.
    pub regeneration: i32,
    /// ≙ `A.float[26]` — живой бонус зрения, `sub_516CD0` type 0 (единственный float-канал: `A.float[26] += float(amount)`); лист прибавляет к радиусу ([`crate::level::scene::hero_trait_values`]). Старт с `worn.sight`.
    pub sight_bonus: f32,
    /// Применённое распределение очков: восемь сумм, списанных `crate::level::scene::GameScene::leveluper_commit` (`589840`) при закрытии листа или смене героя, в порядке [`crate::logic::levelup`] (сила, ловкость, реакция, точность, интеллект, механика, зрение, HP).
    /// Ловкость и механика (у оригинала каналы `A[13]`/`A[14]` БЕЗ пары-бонуса, `sub_581860`/`sub_5165A0`) — единственный канал: [`crate::level::scene::hero_trait_values`] прибавляет их к базе; у остальных сумма лежит в парных бонус-каналах,
    /// а массив остаётся БЛОКОМ B (правая колонка `maxstrength..maxhealth`, `sub_589BE0`): база + применённое, без снаряжения. HP — исключение: применение растит `health.max` напрямую, B(HP) читается оттуда.
    /// Нули при спавне: блоки A и B свежего тела совпадают.
    pub levelup: [i32; crate::logic::levelup::TRAIT_COUNT],
    /// Столбец `rank` из `people.txt`, снимок как [`Self::wisdom`]: сторона ИГРОКА для [`crate::logic::trade::rank_allows`] (`sub_5882C0`: `thing.min_rank <= rank`, ранг читается с сущности `"player"`, `TraderInfo+4`).
    /// Особой сущности `"player"` у порта нет — ранг берётся с [`crate::level::scene::GameScene::selected`], чьи кошелёк и рюкзак показывает экран торговли (`buy` в `crate::level::scene::GameScene::click_trade_slot`). `0` у машины и торговца.
    pub rank: i32,

    /// `people.txt`/`tech.txt`, колонка `danger_points` — вес тела в «опасности», которой `EnemyMusicChanger` (`sub_50E110`) ведёт индекс боевой темы. Снимок при загрузке (таблицы не переживают `load_population`).
    /// Человек хранит колонку по `+0x3C` (`[ДИЗ 0x519DDF: lea eax,[ebx+0x3C]` перед `operator>>(int&)`), техника — по `+0x6C` (`{ДИЗ 0x51B0ED}`); читатели `[ДИЗ 0x516690: mov eax,[ecx+3C]]` и `[ДИЗ 0x537F40: mov eax,[ecx+6C]]`. `0` у торговца.
    pub danger_points: i32,
    /// `people.txt`, колонка `cannot_dismiss` — «этого бойца нельзя выгнать». Снимок нужен ради ОТРИЦАНИЯ: `{ДИЗ}` `sub_5193A0` (`HumanInfoReader`) пишет байт `+108` как `не cannot_dismiss` —
    /// `0x51A543..0x51A5AC` сравнивает ячейку с `yes`/`1`/`true` и кладёт `0` при совпадении, `1` иначе (`0x51A5B2 mov byte [edi+0x6c], al`); умолчание до разбора — `0x5195F1 mov word [ebx+0x6c], 0x101`, то есть `1`.
    /// Байт решает два вопроса: предел отряда «5 на категорию» (`sub_5C64B0`) и «спрашивать ли игрока при вступлении» (`sub_5C62E0`: `+108 == 0` — не спрашивать).
    /// `{ДАН}` из 166 строк `people.txt` `cannot_dismiss = yes` стоит ровно у `player` ⇒ предел отряда на поставочных данных — 6 персонажей: игрок плюс пять героев.
    pub cannot_dismiss: bool,
    /// `sub_517300`: колонка `type` строки `tech.txt` = `robot` — тело можно ВЗЛОМАТЬ (шаг 2 [`crate::logic::hack::test`]). `false` у людей и 37 строк `type = tech` (машины, автобусы, ворота), которые оригинал отвергает сразу.
    pub is_robot: bool,
    /// `sub_517340` — колонка `type` строки `tech.txt` = `tech`; разбор и адреса — [`crate::logic::hack::is_tech`]. `false` у человека, торговца и 22 роботов, `true` у 37 строк техники.
    pub is_tech: bool,
    /// `tech.txt::intelligence` (`sub_516C60` = `[data+0x44]`) — насколько трудно взломать робота; `0` у человека (и у поставочных `type = tech`).
    pub intelligence: i32,
    /// `tech.txt::expirience_for_hack` (`sub_537FB0`) — награда хакеру за взятого робота; опечатка в имени колонки оригинала сохранена.
    pub experience_for_hack: i32,
    /// `tech.txt::capacity` — сколько мест в носителе: `прототип+0x5C`, читает `sub_4714E0` `[ДИЗ 0x4714E0: mov eax, [ecx + 0x5C]]`, сравнивает со счётчиком экипажа слот 3 `sub_5804D0` `{ДИЗ 0x580515..0x58052C}`.
    /// Снимок при загрузке, как [`Self::intelligence`]. `0` у человека, торговца и 22 роботов (колонка не нулевая ровно у строк `type = tech`): посадить в них нельзя — ответ данных, не отдельная проверка.
    pub carrier_capacity: i32,
    /// `tech.txt::drive` — навык, нужный для руля: `прототип+0x60`, `sub_5165B0` `[ДИЗ 0x5165B0: mov eax, [ecx + 0x60]]`, сравнение — [`crate::logic::carrier::takes_the_wheel`].
    /// `{ДАН}` разброс: `20`–`35` у машин, `40`/`800` у городских автобусов, `100` у шагающих; `0` у людей, торговцев и роботов.
    pub driver_skill_required: i32,
    /// Факты очков хода (`logic::movepoints::character_movement`), посчитанные ОДИН раз при загрузке по статам `people.txt` и носимому; `None` у [`Section::Vehicles`]/[`Section::Traders`]
    /// (формулы `unit_inv.txt` применимы к телам `people.txt`, [`crate::logic::movepoints::character_movement`]) и при незагрузившемся `Scripts/pol/unit_inv.txt` (диагностика в `crate::level::scene::load_population`).
    /// Снимок ФОРМУЛ (цена гекса, носимый вес, что дадут в начале хода); живой тратимый баланс — [`Self::current_mp`].
    pub movement: Option<crate::logic::movepoints::CharacterMovement>,
    /// ЖИВОЙ баланс очков движения тела — `int` из `stats[+0x0C]` оригинала (`0x518DF0`), единственное число, которое читают все потребители МП порта. Падает при ходьбе (`crate::logic::movepoints::spend_mp`, по разу на вошедший гекс) и ПРИСВАИВАЕТСЯ — не прибавляется — в начале хода стороны (`crate::logic::turn::mp_restore`, `sub_51FCC0`: остаток прошлого хода не переносится).
    /// `None` ровно когда [`Self::movement`] — `None` (техника из `tech.txt` с отдельным пулом `core[+64]`, который здесь не моделируется; торговец; нет `unit_inv.txt`): «порт не ведёт МП для этого тела», а не `Some(0)` — «потратил всё». Инициализируется при загрузке [`crate::logic::movepoints::CharacterMovement::turn_start_mp`], как если бы ход только начался: `sub_530710` делает то же для начинающей стороны, а `GameScene::load` сразу сам начинает ход игрока.
    pub current_mp: Option<i32>,
    /// Шаг 4 `sub_530710` `{ДИЗ 0x530881..0x530897}` (turn26): величина, ОТНИМАЕМАЯ в начале хода от только что залитого баланса очков — оригинал читает `person+0xE8` и подаёт с минусом в `sub_518DF0`
    /// (тот же шов [`crate::logic::movepoints::spend_mp`], что списывает гексы: боевой гейт и зажим нулём внутри). Шаг 1 заливает, шаг 4 отнимает: порт с одним шагом 1 перегрантит очки телу с ненулевым полем.
    /// Писатель — шок: `sub_514350` → `sub_5147A0(3, ..)` кладёт в `+0xE8` весь перенесённый штраф, а в два следующих слота (`+0xEC`, `+0xF0`, [`crate::logic::units::stun::StunQueues::mp_tail`]) его остаток; `take_shock` ([`Self::take_shock`]).
    pub mp_correction: i32,
    /// Хвосты очередей шока и электричества ([`crate::logic::units::stun::StunQueues`]): пишут [`Self::take_shock`]/[`Self::take_electric`], читает и сдвигает начало хода.
    #[serde(default)]
    pub stun: crate::logic::units::stun::StunQueues,
    /// YOLO «извлечение имплантов с последствиями» ([`crate::logic::implant_fade`]): тело обездвижено до начала своего следующего хода. В оригинале поля нет; в сейве едет НЕ полем тела (раскладка тела общая с остальной моделью), а куском верхнего уровня `SaveData::implant_penalties`.
    #[serde(skip)]
    pub implant_shock: bool,
    /// YOLO: незавершённые штрафы вынутых имплантов (три хода восстановления). В оригинале поля нет; едет в сейве куском `SaveData::implant_penalties` (см. `implant_shock`).
    #[serde(skip)]
    pub implant_fades: Vec<crate::logic::implant_fade::ImplantFade>,
    /// Шаг 2b `sub_530710` `{ДИЗ 0x5307b8..0x530835}` (turn26): периодический урон в начале хода — оригинал читает `person+0xC4`, подаёт с минусом в `sub_5142C0` (единственный писатель живого HP), растит слоты штрафа (`sub_526B50`),
    /// тиражирует как `{amount, тип 6 = flame}` (таблица `sub_52FB70`), а при пустом пуле зовёт `sub_518BC0(тело, 0)` и ДОСРОЧНО завершает обработку тела.
    /// Поле — голова трёхходовой очереди `+0xC4/+0xC8/+0xCC` (очереди `+0x70..+0xFC` по 3 слота сдвигает `sub_51FED0` в начале хода). Писатель — ветка «тип 0» `sub_5147A0` {ДИЗ 0x5147B1}: прибавить величину во ВСЕ три слота (урон три хода подряд).
    /// Но в 1.64 ветка недостижима: единственный вызов `sub_5147A0` — из `sub_514350` с типом 3 (шок), других ссылок в образе нет; ещё `+0xC4` пишет только сериализация `sub_517B20`. Итог: у оригинала «горения после огня» нет, поле всегда 0 {ДИЗ}.
    pub periodic_damage: i32,
    /// Скорость корневого движения `SimpleStand`/`class`/`Walk` тела; парная `Run` — [`Self::run_speed`], какую получает идущее тело, решает [`Self::gait`] (`crate::logic::movement::walking_speed`).
    /// Замер ОДИН раз при загрузке по ПЕРВОМУ клипу пула (детерминированно: любой клип равноценен, каждому вызывающему нужно одно число). `None` у [`Section::Vehicles`]/[`Section::Traders`] (как [`Self::movement`])
    /// и при пустом пуле `Walk` (нет `*_wk_*`/`*_walk_*` клипов вида/класса — редко, но бывает).
    pub walk_speed: Option<f32>,
    /// Скорость корневого движения `SimpleStand`/`class`/`Run`, замеренная так же, как [`Self::walk_speed`] (тот же [`crate::logic::movement::walking_speed`], первый клип пула), но по строке `Run` матрицы видов.
    /// `None` при пустом пуле — то же условие, что `false` у [`Self::can_run`]: тело, которое порт переводит в [`crate::logic::movepoints::Gait::Run`], всегда имеет здесь число.
    /// У оригинала нет константы скорости бега: бег быстрее, потому что корневой трек клипа `Run` уносит дальше за секунду (`human.txt`/`Pistol`: `p_st_walk` `2.70 u/s`, `p_st_run` `5.14 u/s` при `anispeed = 1.5`); отсюда два поля, а не множитель.
    pub run_speed: Option<f32>,
    /// ЖИВАЯ походка тела — `GraphHuman+44` оригинала (`1` бег, `2` шаг; `0x545F70`). Пишется ТОЛЬКО через [`crate::level::scene::GameScene::set_gait`] (вето `sub_545F70`); при загрузке [`crate::logic::movepoints::Gait::Walk`], как у оригинала.
    /// Переживает конец хода ([`crate::logic::turn::mp_restore`] её не трогает): оригинал держит флаг между ходами и даже сейвами, перепроверяя через `canRun` (`0x545F70`).
    pub gait: crate::logic::movepoints::Gait,
    /// ЖИВАЯ стойка тела — `GraphHuman+48` (`1` присед, `2` стоя; `0x545FC0`). Пишется ТОЛЬКО через [`crate::level::scene::GameScene::set_stance`]: предпроверка ОД `sub_527F40`, вето скафандра `sub_514AF0`, цена `mps_for_pose_change` (`7`).
    /// При загрузке [`crate::logic::movepoints::Stance::SimpleStand`]: свежий `GraphHuman` — `sub_545720` пишет литеральный `0` в `+48`, читатели проверяют `== 1` ([`crate::logic::movepoints::Stance`]; единственное место, где `0` не равен `2` — [`crate::logic::movepoints::stance_change_cost`]).
    /// Как [`Self::gait`], переживает конец хода и пишется в сейв.
    /// `GuardStand` достижим: производитель — [`Self::alert`] (`GraphHuman+52`), решает `sub_528D60`.
    pub stance: crate::logic::movepoints::Stance,
    /// `GraphHuman+52`, «подрежим стояния»: `true` ≙ `1` («вижу враждебного»), `false` ≙ `2` («никого не вижу»).
    /// `{ДИЗ 0x5460C0}` — единственный писатель, семь инструкций: `mov [ecx+0x34], eax`, затем переустановка стойки старым `[ecx+0x30]`. `{ДИЗ 0x546024..0x546032}` — единственный читатель: `cmp [edi+0x34], 2; setne al; inc eax`:
    /// поза `2` ([`crate::logic::movepoints::Stance::GuardStand`]) при подрежиме `1`, поза `1` ([`crate::logic::movepoints::Stance::SimpleStand`]) при `2`.
    /// ⛔ Отдельное поле, как у оригинала (присед в `+48`, подрежим в `+52`, присевшему подрежим тоже пишут — проявится при вставании); [`Self::stance`] слил оба в один тип, поэтому подрежим хранится рядом.
    /// Пишет `crate::level::scene::GameScene::recompute_alert_stances` ≙ `sub_510000` + `sub_528D60`. При расстановке `false` (`sub_545720` кладёт в `+52` литеральную `2`).
    pub alert: bool,
    /// Единственный вход `sub_514AF0` (`canCrouch`): держит ли слот `body` броню с колонкой `suit` = `scuba` в `armors.txt` ([`crate::logic::movepoints::wears_scuba`]). Снимок: `item_sets.txt`/`armors.txt` закрываются с возвратом `crate::level::scene::load_population`.
    /// Одно из трёх слагаемых [`Self::can_run`]: при смене стойки `can_run` пересчитывается без открытия таблиц.
    pub wears_scuba: bool,
    /// Близнец [`Self::walk_speed`] по строке `Walk` блока **`Sit`** — скорость ПРИСЕВШЕГО тела. `None`, если ячейка клипов не даёт (у целых видов, `civilian.txt`, блок `Sit` пуст).
    pub crouch_walk_speed: Option<f32>,
    /// Близнец [`Self::run_speed`] по строке `Run` блока `Sit`. У оригинала достижим только скриптовым `SetRun` (`Switch2Sit` форсирует шаг), у порта недостижим; замеряется для полноты и пересчёта [`Self::can_run`].
    pub crouch_run_speed: Option<f32>,
    /// Сколько клипов `Run` разрешил каждый блок стойки для тела: `[стоя, присед]`, индекс — [`Self::stance`]`.is_crouching()`. Третье слагаемое [`crate::logic::movepoints::can_run`], по стойкам, чтобы [`Self::can_run`] пересчитывался при смене стойки без чтения файла вида.
    /// Клип-слагаемое — свойство ячейки `(стойка, класс, Run)`, а не тела. Контрпример поставки (замер): блок `Simple Stand` `mortimer.txt` заполняет `Run` у семи из восьми классов (кроме `Cannon`), блок `Sit` — только у `Grenade`:
    /// присевший Мортимер с любым оружием кроме гранаты бежать не может, хотя стоя тот же вердикт «может».
    pub run_clips_by_stance: [usize; 2],
    /// Вердикт `sub_514A70`, ОДИН раз при загрузке по трём входам: броня в слоте `body`, класс оружия из `hands`, есть ли у вида/класса клип `Run` ([`crate::logic::movepoints::can_run`]).
    /// Пересчитывается при каждой смене стойки ([`crate::level::scene::GameScene::set_stance`]): третье слагаемое читает `Run` ТЕКУЩЕЙ стойки ([`Self::run_clips_by_stance`]).
    /// Оригинал перепроверяет: `sub_520290` заново вызывает `setGait` после смены снаряжения, а бегущее тело гасится тем же вето. У порта живых смен снаряжения нет (ячейки `hands`/`body` зафиксированы при спавне), поэтому расчёт при загрузке точен;
    /// когда инвентарь станет изменяемым, поле нужно пересчитывать на этом шве и перезапускать [`crate::level::scene::GameScene::set_gait`] — потому вето в `pub`-предикате, а не внутри загрузчика.
    pub can_run: bool,
    /// В какую КОЛОНКУ `species/*.txt` положил тело слот `hands` (`sub_548020` → `crate::logic::hold::weapon_class_of`): определяется тем же проходом, что пулы клипов, и хранится как один из трёх входов [`Self::can_run`],
    /// не восстановимый из этой структуры (`PlacedCharacterInstance` держит пулы, а не колонку; `PlacedCharacter` потребляется `crate::level::scene::load_population`). `None` у [`Section::Vehicles`]/[`Section::Traders`] и у тел с неразрешившимся видом/скином.
    pub weapon_class: Option<WeaponClass>,
    /// Путь `species/*.txt` тела (колонка `animations` из `people.txt`, у торговца — его колонка), снимок при загрузке: `PeopleTables` сцену не переживает, а переразрешение пулов при смене класса оружия (`crate::level::scene::GameScene::reread_weapon_class`) без пути невозможно.
    /// Пусто — колонка не разрешилась (класс не меняется: [`Self::weapon_class`] `None`).
    pub animations: String,
    /// `(sight_radius, sight_angle_degrees_full)` из строки `people.txt`/`tech.txt` — снимок двух колонок, что нужны [`crate::logic::vision::Spectator::new`] (таблицу сцена после `crate::level::scene::load_population` не держит).
    /// `None` у [`Section::Traders`] (статов зрения нет) и неразрешённого `sys_name` ([`crate::logic::vision::spectator_for`]).
    pub sight: Option<(f32, f32)>,
    /// ЖИВОЙ пул HP — `pool[+7]` оригинала (`crate::logic::health`, `0x5142C0`: пул —
    /// `sub_516680(person) = *(person+19)`, `sub_5142C0` — единственный писатель с зажимом
    /// `0..=max`, как [`crate::logic::health::Health::apply_delta`]); читается с той же строки
    /// `people`/`tech`, что [`Self::sight`] (колонка `health`). `None` ≠ «0 HP»: у торговца пула
    /// нет (`sub_516680` не нашёл бы объекта); `Some` с `current == 0` — смерть
    /// ([`crate::logic::health::Health::is_dead`]); при загрузке
    /// [`crate::logic::health::Health::full`].
    /// Что тело несёт — разрешается ОДИН раз при загрузке ([`crate::logic::loadout::equip`]) и
    /// становится владеющим ([`crate::logic::carried::carry`]): иначе семь колонок спавна терялись.
    pub inventory: crate::logic::death::Inventory<crate::logic::carried::Carried>,
    /// ≙ поле `+72` объекта ХРАНИЛИЩА тела: читает `sub_516C40`, пишет `sub_51FC00` (оповещение
    /// `0x1F`); говорит, ОТКУДА берётся активный предмет. `sub_516A10` («дай активный предмет») —
    /// весь смысл флага {ВЫВ — целиком Hex-Rays-псевдокод}:
    /// ```text
    /// if ( *(this + 7) + 8 != 4 || *(this + 18) != 1 )   // 18 dwords = +72 bytes
    ///     v3 = slots[3];                                  // slot 3, group 3 = the HANDS
    /// else
    ///     v3 = FastAccessStrategy(*(this + 71))->current();
    /// ```
    /// `false` = руки, `true` = курсор быстрого доступа ([`Self::fast_access_slot`]), обходящий
    /// группу `8` (все слоты кроме `0`: рюкзак и всё надетое,
    /// [`crate::logic::death::Group::Everything`]). ⛔ Это не флаг «инвентарь открыт»: `B`
    /// переключает именно его и экрана не открывает ({ДИЗ}), кнопка HUD `13` (`sub_56B780`) — та же
    /// цепочка ({ВЫВ}). При загрузке `false` (объект хранилища оригинала обнулён).
    pub fast_access: bool,
    /// ≙ курсор `StrategyDetail::UsualFastAccessStrategy` (`*(storage + 71)`): слот, из которого [`Self::fast_access`] `== true` читает активный предмет.
    /// Двигает `sub_56EFF0(hero, 0/1)` (`[`/`]` и две стрелки HUD), которую `sub_56DE20` не пускает, пока [`Self::fast_access`] опущен. `None` при загрузке — «стратегия ни на что не указывает», порт читает как «нет активного предмета» ([`crate::level::scene::GameScene::active_item_slot`]).
    pub fast_access_slot: Option<usize>,
    /// Предмет под курсором быстрого доступа, каким его видели в последний кадр: когда слот опустеет (бросок, выброс, перекладка), порт уже не знает, ЧТО там лежало, а выбор следующего ({ПСК sub_581BB0}) сравнивает кандидатов именно с ушедшим предметом. Рендер-кэш: в сейв не идёт.
    #[serde(skip)]
    pub fast_access_item: Option<crate::logic::carried::Carried>,
    /// Вид пропа, который рендереру ПОСЛЕДНИМ сказали рисовать у тела — от него разница в `crate::level::scene::GameScene::render` пушит [`crate::level::gpu::GpuLevel::set_character_held_kind_override`]. Стартует с `held_kind` при загрузке: тело с активным предметом, с которым оно появилось, ничего не пушит.
    pub drawn_prop_kind: Option<usize>,
    /// Вид ОБЛИКА тела (скин по надетой броне), который рендеру ПОСЛЕДНИМ сказали рисовать; `None` — «рендер держит слепок загрузки». Рендер-кэш: в сейв не идёт (после загрузки сейва рендер свежий, а `None` ровно это и значит).
    #[serde(skip)]
    pub drawn_body_kind: Option<usize>,
    /// «Эту фразу про оружие тело уже говорило» — четыре бита `sub_5805B0` ([`crate::logic::sound::weapon_voice`]), по одному на калибр.
    /// `{ДИЗ}` `sub_5805B0` взводит бит ПЕРЕД репликой (`this+4 |= маска`) и снимает только вместе с объектом (`HumanSoundStrategy`, наблюдатель озвучки ТЕЛА): «один раз» = на время жизни тела на карте, у порта — жизнь [`PopulationPlacement`] (расстановка пересобирается на каждой загрузке).
    /// ⚠️ `{ВЫВ}` Переживает ли бит переход между картами в оригинале — не установлено
    pub said_weapon_voices: u8,
    /// Колонка `accuracy` строки `people.txt` — стрелковый член формулы точности (снимок, как [`Self::sight`]). `None` у машины и торговца.
    pub accuracy: Option<f32>,
    /// Колонки `strength` и `dexterity` той же строки (снимок, как [`Self::accuracy`]): бросок гранаты ([`crate::logic::grenade`]) читает `strength` — дальность, `dexterity` — разброс.
    /// ⚠️ Порт читает БАЗОВЫЕ колонки: геттеры оригинала — `sub_516760` для силы (`pool[+11] + pool[+21]`, база ПЛЮС живой модификатор) и `sub_581860` для ловкости (голый `pool[+13]`).
    /// Живого пула статов у порта нет ([`Self::stat_penalties`]: штраф ран существует, но ни из чего не вычитается), так что модификатор недоступен, а не проигнорирован; с ним сила получит слагаемое, ловкость — нет.
    /// `None` у машины и торговца.
    pub strength: Option<i32>,
    /// См. [`Self::strength`] — та же строка, голая колонка `sub_581860`.
    pub dexterity: Option<i32>,
    /// ЗАПИСАННЫЕ базы точности и ловкости: от них `sub_526BE0` пересчитывает живые каналы A\[10\]/A\[13\] при каждой смене ОЗ (`{ДИЗ 0x526C30}` читает запись, `{ДИЗ 0x526C43}` множит на долю здоровья).
    /// Сами каналы — [`Self::accuracy`]/[`Self::dexterity`]: раны их СНИЖАЮТ, лечение возвращает, полное здоровье ставит ровно запись. `0` без строки `people.txt` (техника/торговец) — резак таких не трогает.
    pub record_accuracy: i32,
    /// См. [`Self::record_accuracy`] — база ловкости (запись `people.txt`).
    pub record_dexterity: i32,
    /// `reaction` и `mechanics` того же ряда `people.txt` — снимок (таблицы не переживают загрузку) под ЛЕВУЮ колонку листа персонажа: `sub_58AD60` берёт восемь чисел у слота 3 менеджера повышения и раскладывает по виджетам
    /// `strength dexterity reaction accuracy wisdom mechanics sight health` [ДИЗ `0x58AD60`, порядок индексов 0..7 = порядок присваиваний в кадре, `sub_46D580` читает их полями `a2[6]`..`a2[12]` и `a2[18]`].
    /// ⚠️ Уточняет прежнюю разведку, где индексы `2` и `7` были «реакция или зрение — не установлено», а `6` предположительно здоровье {ВЫВ}: экран расставляет однозначно — `2` = реакция,
    /// `6` = зрение (единственный float-геттер; `sight_radius` в `people.txt` дробный), `7` = здоровье. `None` у машины и торговца.
    pub reaction: Option<i32>,
    /// См. [`Self::reaction`] — колонка `mechanics` (индекс `5`, «вождение»).
    pub mechanics: Option<i32>,
    /// Три колонки сопротивлений той же строки; нули без строки — это «удар не гасится», а не заглушка.
    pub resistances: crate::logic::damage::Resistances,
    pub health: Option<crate::logic::health::Health>,
    /// {РЕШ YOLO} Номер машины в памяти партии ([`crate::logic::vehicle_memory`]): заводится, когда в машину впервые садится боец отряда. `None` у людей и у техники, в которой отряд не ездил.
    #[serde(default)]
    pub kept_car: Option<u32>,
    /// Опыт, уровень, свободные очки и мораль живого тела ≙ блок A (`sub_516680`: `+0x10`/`+0x14`/`+0x18`/`+0x24`).
    /// Только у людей: раздача опыта фильтрует kind `0x100` (`{ДИЗ 0x52687C: push 0x100}`), а штраф смерти у техники не срабатывает (`sub_5274C0` выходит при непустом слоте 7). Начальные значения и правила — [`crate::logic::experience::Experience`].
    pub experience: Option<crate::logic::experience::Experience>,
    /// Сколько опыта стоит смерть тела: колонка `experience` строки `people.txt` (`[HumanInfo+0x30]`, геттер `sub_581850`) либо `expirience_for_kill` строки `tech.txt` (геттер `sub_516430`); снимок при загрузке, как [`Self::tech_weapon`].
    /// Величину берёт `sub_50F7F0` (`слот 5 → человек / слот 7 → техника`) и передаёт в `sub_526770`, ЕСЛИ сторона убийцы равна 4.
    pub exp_for_kill: i32,
    /// Колонка `fibre` строки человека — доля штрафа морали при смерти `trunc((1 − fibre) × (−40))` (`sub_5274C0`, читатель `sub_537F90` = `[identity+0x70]`; поле `{ДИЗ 0x519D93..0x519D9D}`). Снимок, как [`Self::exp_for_kill`]. 0.0 у не-людей.
    pub fibre: f32,
    /// Колонка `levelup_rise` строки человека — очки характеристик за уровень (`sub_527530`, множитель `[identity+0x38]`, `{ДИЗ 0x519D15..0x519D4F}`). Снимок. 0 у не-людей.
    pub levelup_rise: i32,
    /// `ai_min_damage` строки человека (`person+0x1A0`, доля): порог урона клетки у
    /// `AssaultHexComparator` и годности позиции `sub_5B6130` (`sub_5B23E0(я)` → строка тела).
    /// Снимок, как [`Self::fibre`]; разбор и ошибка оригинала — [`crate::logic::people::read_ai_columns`].
    /// В поставках колонки нет — `0.5` у всех; сейвы без поля читаются с тем же значением.
    #[serde(default = "default_ai_min_damage")]
    pub ai_min_damage: f32,
    /// `ai_min_accuracy` строки человека (`person+0x1A4`, проценты): порог шанса `sub_5B6130`.
    /// В поставках колонки нет — `70`.
    #[serde(default = "default_ai_min_accuracy")]
    pub ai_min_accuracy: i32,
    /// Фракция `alignment.txt`, за которую воюет тело: `label` строки спавна выбирает строку
    /// `Scripts/Spawn/ai.txt`, её `subteam` — ключ `alignment.txt` (данные: все 51 различных
    /// `label` разрешаются в `ai.txt`, каждый не-`none` `subteam` объявлен в `alignment.txt`).
    /// СНИМОК данных расстановки, не сторона: единственный писатель контекста подкоманды —
    /// расстановка (`{ПСК 0x5526E0:130..143}`: `subteam` из `ai.txt`, `none`/пусто контекста не
    /// создают, ворот по стороне нет), смена стороны контекст уничтожает (`{ДИЗ 0x528979}
    /// sub_5287F0 → sub_51F9E0(e,0)`). Поэтому у тела стороны игрока ПУСТО: все восемь поставочных
    /// строк `team=player` (`h_house`, `cybercenter` ×3, `prison` ×3, `h_sandbox`) стоят с `label
    /// some_label` → `ai.txt none` {ДАН}. Сторона `4` во враждебности — литерал `"player"` со стека
    /// `sub_5767A0` (`Self::hostile_between`, [`crate::logic::alignment::PLAYER_FACTION`]); пусто и у
    /// гражданских (`none`) — ничей враг.
    pub subteam: String,
    /// Колонка `type` файла `people.txt` — снимок строки тела, `None` у техники и торговцев (их в `people.txt` нет).
    /// Читает одно место — `crate::level::scene::GameScene::recompute_alert_stances`: `sub_528D60` начинается со сторожа `прототип+0x1A8 == 3`, тройка — `civilian` (`{ПСК 0x5134B0}`: `none 0`, `hero 1`, `enemy 2`, `civilian 3`, `antihero 4`, `questholder 5`).
    /// У [`crate::logic::people::PersonRole`] шестого значения (`questholder`) нет: в 166 поставочных строках его нет, уходит в `Unknown`; сторож сравнивает ровно с тройкой, так что ненаблюдаемо.
    pub role: Option<crate::logic::people::PersonRole>,
    /// Поведение из строки `ai.txt` тела (`patrol`, `fixed`, `randomNPC(4)`, …).
    /// ⚠️ Несётся и логируется, но НЕ исполняется: [`crate::logic::ai_turn`] гонит ОДНУ форму листа для всех тел, потому что шесть тел состояний, отличающих `patrol` от `fixed`, не прочитаны (`0x59CCE0`).
    pub behaviour: crate::logic::ai_table::Behaviour,
    /// Колонка `morale` строки `people.txt` — единственный вход таблицы паники (`crate::logic::panic`). `None` у машины и торговца.
    pub morale: Option<i32>,
    /// Собственное состояние паники тела и его длительность — по селектору на тело, как у каждого `PanicBehaviour` оригинала.
    pub panic: crate::logic::panic::PanicSelector,
    /// «В меня стреляли» — клетка стрелявшего, либо `None`, если с последнего взгляда узла никто не стрелял.
    /// У оригинала это на УЗЛЕ (`AssaultEnemyNode+60/+64`, флаг `+68`), пишет `sub_5A44A0` через слушатель урона узла; у порта на ТЕЛЕ: путь урона — единственное место, знающее геометрию писателя,
    /// а гейт состояния узла (`2 <= state <= 4` отказывает в записи) применяет [`crate::logic::ai_turn::AiSide`]. Читает только узел штурма: `FixedEnemyNode` на обстрел не реагирует.
    pub shot_at_from: Option<usize>,
    /// «Мне сообщили о враге» — клетка, где союзник в пределах `22.0` последним сообщил врага; `AssaultEnemyNode+48` (сущность) плюс `+52/+56` (клетка).
    /// `sub_5A5460` (слот vtable, которого зовёт тревога) хранит БЛИЖАЙШИЙ доклад: при уже записанном сравнивает `dist(me, stored)` с `dist(me, new)` и заменяет только при более близком (`crate::level::scene::GameScene::alert_allies` повторяет сравнение).
    pub reported_enemy_at: Option<usize>,
    /// КТО сообщил — союзник, чей доклад лежит в [`Self::reported_enemy_at`]. У оригинала это само поле `+48` узла: непустой номер = «доклад ждёт» и «вот кто принёс»; пишет `sub_5A5460` (слот 9 — ближайший доклад).
    /// У порта флаг и клетка в [`Self::reported_enemy_at`], репортёр рядом. Нужен событию 3 (`sub_5A4650`): репортёр умер → доклад снят целиком ([`crate::logic::ai_turn::AiWorld::forget_dead_report`]).
    pub reported_enemy_reporter: Option<usize>,
    /// `CheckPoints` узла `CivilianNode` тела — ЕДИНСТВЕННАЯ точка, к которой оно идёт сейчас, с курсом по прибытии.
    /// Оригинал вешает объект на узел (`+28`); у порта на теле, как [`Self::shot_at_from`]: для розыгрыша нужны сетка и генератор уровня, которых у узла нет.
    /// `None`, пока узел не спросил — «круг ещё не ходили»; `crate::level::scene::GameScene::civilian_point` разыгрывает на месте, а не отказывает.
    pub civilian_point: Option<crate::logic::checkpoints::CheckPoint>,
    /// Событие `5` наблюдателя `CivilianNode` (`sub_59AD60` → `sub_598AB0`) — единственное чувство гражданского, ждущее передачи узлу.
    /// Ничего другого он не замечает (ни смерть соседа, ни проходящего врага, ни тревогу другого узла): `sub_59AD60` декодирует ровно два события, второе (`6`, шум в `10.0`) лишь заставляет ГОВОРИТЬ, подсистемы разговора у порта нет.
    /// Глаза гражданскому не давать.
    pub civilian_hit: Option<Option<ai_node::CivilianAttacker>>,
    /// Режим огня СЛЕДУЮЩЕГО выстрела тела — состояние, которое пишут кнопки `GameFormDetail::WeaponSelector` (`Switch2Aimshot`/`Switch2Snapshot`/`Switch2Autoshot`) и читает `sub_516640` (`*(this + 21)`) для очереди `sub_537FF0` (`mode == 2`).
    /// На ТЕЛЕ, как у оригинала: `sub_5BA9C0` читает режим с стреляющей сущности, не с интерфейса. [`crate::logic::accuracy::FireMode::Aimed`] при загрузке: `sub_5B9E60` копирует то, что сущность уже несёт, загрузка режим не пишет, порт стартует с режима своего переключателя.
    /// Множители быстрого/очереди ([`crate::logic::accuracy::FireMode`]) и их цены ([`crate::logic::shot::mp_cost`]) достижимы только через это поле (`crate::level::scene::GameScene::fire_between`).
    pub fire_mode: accuracy::FireMode,
    /// Пять штрафов характеристик от накопленных ран — `pool+23..+27` `sub_526B50`, через [`crate::logic::treatment::StatPenalties::after_health_change`] на КАЖДОЕ изменение [`Self::health`].
    /// ⚠️ Из характеристики пока не вычитается ([`crate::logic::treatment`]): живых характеристик порт нигде не пересчитывает, потребителя нет; штраф существует в живой игре и двигается со здоровьем.
    pub stat_penalties: crate::logic::treatment::StatPenalties,
    /// ≙ счётчик шагов сквозь опасную зону на стратегии тела — `strategy[+88]` ({ДИЗ} `sub_5BF2B0`: `sub_470F70 + 1` → `sub_471FA0`, проверка `counter % 5 == 0`).
    /// За ВСЮ ЖИЗНЬ тела (не за маршрут): каждый ВОШЕДШИЙ шаг на горящую клетку инкрементирует, КАЖДЫЙ ПЯТЫЙ наносит урон `amount` типом flame (`crate::level::scene::GameScene::scorch_walker_on_fire`).
    pub fire_steps: u32,
    /// Замыкающая ветка `sub_582180`, когда тело умерло и опустошено — [`crate::logic::death::corpse_fate`]. `None`, пока живо (и навсегда у тела, здоровья которого порт не ведёт).
    /// Состояние «мёртв и пуст» для `crate::level::scene::GameScene::retire_dead_body`: инвентарь ушёл в `crate::level::scene::GameScene::world_drops`, судьба говорит, оставил бы оригинал труп. Одновременно сторож идемпотентности: тело раздевается ровно один раз.
    /// У тела с СОГЛАСИВШЕЙСЯ стратегией гибели поле никто не увидит: смерть снимает запись целиком (`{ДИЗ 0x518C28..0x518C63}`), номер сразу достаётся следующему созданному телу.
    /// Живым сторожем поле остаётся для стратегии, отказавшейся отдавать слот ([`crate::logic::death::DeathStrategy::FeralCar`]): такая сущность лежит в реестре дальше, и второе замечание смерти обязано ничего не делать.
    pub corpse: Option<crate::logic::death::CorpseFate>,
    /// Биография тела — то, что показывает textbox `content` у `HeroInfoScreen`.
    pub description: String,
    /// Отображаемое имя: то, что даёт `sub_52B5B0` и что `sub_550FB0` ставит перед `": "` в строке реплики. Снимок ([`crate::logic::people::PeopleTables`] после загрузки не держится).
    /// Уже локализовано ([`crate::logic::people::PeopleTables::localize`]): `people.<sys_name>.name` / `tech.<sys_name>.name` из `locale2.txt`, а НЕ колонка `name` (расходятся на 210 из 316 поставочных строк).
    /// Пусто там, где пуст ключ overlay — четыре строки; оригинал их тоже показывает без имени.
    pub display_name: String,
}

impl PopulationPlacement {
    /// Тело выбыло из игры — мертво. Единственный предикат всех проверок «может ли тело ещё действовать / может ли что-то действовать на него»; в двух написаниях: это — когда есть размещение, [`crate::level::scene::GameScene::is_gone`] — когда есть индекс.
    /// Второй причины нет — перенос, не упрощение: ею было `disappear(X)` с флагом `vanished`, потому что у порта тело лежало во втором хранилище. `{ПСК 0x51F590}` у движка удаление из реестра = уничтожение объекта: слот обнуляется (`{ДИЗ 0x51F5C2}`),
    /// затем удаляющий деструктор (`[ДИЗ 0x51F5CD: call [eax]]`); «отцепить, но оставить жить» нет. Тело живёт в записи ([`crate::level::scene::Body`]), исчезновение снимает её целиком.
    /// `false` у тела, здоровья которого порт не ведёт (машина с неразрешившейся строкой `tech.txt`): это ДРУГОЕ утверждение, чем «0 HP» ([`Self::health`]); иначе вся техника выбыла бы из игры.
    /// Торговец пула не лишён ([`crate::level::scene::TRADER_HEALTH`]) и «уходит» по общему правилу, как человек.
    #[must_use]
    pub fn is_gone(&self) -> bool {
        self.health.is_some_and(|health| health.is_dead())
    }

    /// ≙ `sub_516CD0(A, type, amount)` — писатель канала `A` по типу эффекта импланта: переключатель оригинала, голое `+=` БЕЗ клампа суммы и БЕЗ проверки `status` (контракт: «нет clamp суммы и нет проверки строкового `status == always`»).
    /// Сопротивления — в [`Self::resistances`]: у порта это хранимая СУММА «база + ношеное» (геттеры оригинала читают сумму `A[15]+A[23]`…), дельта ложится поверх.
    /// ⛔ Вызывается один раз НА УСТАНОВКУ (`crate::level::scene::GameScene::apply_implant_writer` ≙ `sub_516F50`, group = 6, kind = 8): обратного писателя нет (среди прямых вызывающих `sub_516CD0` найден только `sub_516F50`) — снятие/вытеснение бонус НЕ откатывает,
    /// «пересчитать всё по надетому» поверх живых каналов нельзя.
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

    /// Текущее значение живого канала `A`, в который пишет [`Self::receive_implant_bonus`] (для строки лога установки и извлечения импланта).
    #[must_use]
    pub fn implant_channel_value(&self, channel: crate::logic::implants::EffectChannel) -> f32 {
        use crate::logic::implants::EffectChannel;
        match channel {
            EffectChannel::Sight => self.sight_bonus,
            EffectChannel::Wisdom => self.wisdom_bonus as f32,
            EffectChannel::Regeneration => self.regeneration as f32,
            EffectChannel::Strength => self.strength_bonus as f32,
            EffectChannel::Reaction => self.reaction_bonus as f32,
            EffectChannel::Accuracy => self.accuracy_bonus as f32,
            EffectChannel::Shock => self.resistances.shock as f32,
            EffectChannel::Flame => self.resistances.flame as f32,
            EffectChannel::Electric => self.resistances.electric as f32,
        }
    }

    /// Действующий канал точности оригинала — `A[10] + A[20]` (база `people.txt` плюс писаный `sub_516CD0` type 5 бонус) минус ДОЛГ за бег `H[68]` и снятое электричеством ([`crate::logic::units::stun::StunQueues::accuracy_loss`]) (D19/P4: `sub_518C80` снимает штраф тем же писателем, каким начало хода возвращает).
    /// Читают лист ([`crate::level::scene::hero_trait_values`]) и выстрел (`crate::level::scene::GameScene::fire_between`, `unit_accuracy`): один канал, не два расчёта. Клампы `sub_518C80` недостижимы и не моделируются:
    /// штраф зажат действующей точностью при списании (`d = min(..., эффективная_точность)`, слот 1 `sub_5C0720`), восстановление возвращает ровно снятое.
    #[must_use]
    pub fn effective_accuracy(&self) -> f32 {
        self.accuracy.unwrap_or(0.0) + self.accuracy_bonus as f32
            - self.run_accuracy_debt as f32
            - self.stun.accuracy_loss as f32
    }

    /// Действующая сила — `sub_516760` = `A[11] + A[21]`: база `people.txt` плюс живой бонус ([`Self::strength_bonus`]: надетое, импланты, повышения).
    /// Её сравнивает с требованием предмета `sub_52CC20` в `sub_527F80` ([`crate::logic::slots::can_take`]); голая база отказывала прокачанному герою (Максим ВЗ: 58 на листе, отказ на 55). `0` у машины и торговца.
    #[must_use]
    pub fn effective_strength(&self) -> i32 {
        self.strength.unwrap_or(0) + self.strength_bonus
    }

    /// Процент попадания машины: `tech.txt accuracy` минус снятое электричеством, в `[0, 100]` {ПСК sub_5B7360: `sub_52E700(entity, sub_515D10(stats))`, `stats+80`}.
    /// `None` у человека: его точность считает формула `sub_527930`.
    #[must_use]
    pub fn vehicle_shot_accuracy(&self) -> Option<i32> {
        if !self.is_vehicle {
            return None;
        }
        let base = self.tech_weapon.as_ref()?.basic_accuracy_percent;
        Some((base - self.stun.accuracy_loss).clamp(0, 100))
    }

    /// Скорость корневого движения клипа, который тело РЕАЛЬНО сыграло бы, пойди оно сейчас: по
    /// ОБЕИМ осям `(стойка, походка)` из четырёх замеров. Констант скорости и множителей
    /// бега/приседа у оригинала нет: `sub_44E1C0` берёт скорость из играющего клипа, порт замеряет
    /// первый клип каждой ячейки ([`Self::run_speed`]). Откат `run → walk` внутри стойки —
    /// страховка ([`crate::logic::movepoints::Gait::Run`] ставится, лишь когда `Run` ТЕКУЩЕЙ стойки
    /// дал клип, [`Self::can_run`]).
    /// Откат присед → стоя ДОСТИЖИМ: присед не должен обездвиживать тело. Вид поставки может
    /// оставить пустым блок `Sit` или ячейку `Sit`/`<class>`/`Walk`; тогда
    /// [`Self::crouch_walk_speed`] `None`, и `crate::level::scene::GameScene::start_move_to_cursor` тело без скорости
    /// не маршрутизирует. Оригинал так не делает: путь приседа клипа не смотрит
    /// (`crate::logic::movepoints::can_crouch`), ходьба в приседе без гейта (`0x527930`), пустой
    /// `Sit` — откат РЕНДЕРА, не тактическое вето (`crate::level::scene::resolve_stance_pools`). Откат на скорость
    /// СТОЯЧЕЙ ячейки: тело приседает, платит 7 ОД и двойную цену гекса, идёт со стоячей скоростью
    /// (31 из 718 маршрутизируемых `Section::People` на 32 картах: 25 `prostitute.txt`/`Freehands`,
    /// 6 `space.txt`/`Cannon`). ОТСТУПЛЕНИЕ: такие тела в пути играют стоячий IDLE (пустой пул
    /// `Walk` у `SkinPass` откатывается к `Stay`).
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

    /// `sub_514AF0` (`canCrouch`): только проверка скафандра ([`crate::logic::movepoints::can_crouch`] — почему это не `can_run` с выключенными слагаемыми). Это `enabled` собственной `game.button.sit` оригинала.
    #[must_use]
    pub fn can_crouch(&self) -> bool {
        movepoints::can_crouch(self.wears_scuba)
    }

    /// [`crate::logic::movepoints::can_run`] для `stance`: те же три слагаемых, что при загрузке, клип-слагаемое берётся из [`Self::run_clips_by_stance`] для указанной стойки; результат пишет в [`Self::can_run`] [`crate::level::scene::GameScene::set_stance`].
    #[must_use]
    pub(crate) fn can_run_in(&self, stance: movepoints::Stance) -> bool {
        let run_clips = self.run_clips_by_stance[usize::from(stance.is_crouching())];
        // `weapon_class` `None` только у тела без разрешённого вида/скина, а у него `run_clips_by_stance` = `[0, 0]`: вердикт `false` в любом случае, откат сам ничего не решает.
        let class = self.weapon_class.unwrap_or(hold::EMPTY_HANDS_CLASS);
        movepoints::can_run(self.wears_scuba, class, run_clips)
    }
}

/// Умолчание [`PopulationPlacement::ai_min_damage`] для сейвов без поля: `50.0 × f32(0.01)`.
fn default_ai_min_damage() -> f32 {
    crate::logic::people::AI_MIN_DAMAGE_PERCENT_DEFAULT * 0.01_f32
}

/// Умолчание [`PopulationPlacement::ai_min_accuracy`] для сейвов без поля.
fn default_ai_min_accuracy() -> i32 {
    crate::logic::people::AI_MIN_ACCURACY_DEFAULT
}
