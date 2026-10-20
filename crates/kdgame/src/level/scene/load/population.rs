//! Загрузка уровня: заселение (`load_population`), сидячие места, таблицы ИИ и фракций.

use crate::level::assets::LevelAssets;
use crate::level::scene::*;
use crate::logic::placement::PopulationPlacement;

pub(super) mod msav_import;

/// Результат [`load_population`]: наборы скин+материал, расставленные тела, строка отчёта загрузки и отряд, с которым кончается эта загрузка (как он решается — в доке поля `squad` у [`GameScene`]).
pub(in crate::level::scene) struct PopulationAssembly {
    pub(in crate::level::scene) kinds: Vec<CharacterKindInput>,
    pub(in crate::level::scene) characters: Vec<PlacedCharacterInstance>,
    pub(in crate::level::scene) summary: String,
    pub(in crate::level::scene) squad: Squad,
    /// По одному индексу прохода на члена [`World::squad`] — где тело бойца лежит в списке, который садит [`seat_bodies`]. Пусто — «привязку не трогать» (деградировавшая загрузка).
    pub(in crate::level::scene) squad_member_bodies: Vec<Option<usize>>,
    /// Номера, которые тела отряда УЖЕ носят в живом реестре (индекс прохода → номер слота): [`seat_bodies`] обновляет по нему существующую запись, номер сущности переживает карту (`{ДИЗ 0x5107C0}`).
    pub(in crate::level::scene) preassigned: BTreeMap<usize, usize>,
    /// YOLO «Транспорт едет с отрядом»: слоты живого реестра, чья техника пережила заход, но не нашла на новой карте места под след. Запись надо снести, иначе в реестре повисло бы тело со старой карты. Пусто всегда, когда опция выключена.
    pub(in crate::level::scene) unplaced_vehicles: Vec<usize>,
    /// Каждое расставленное тело, сведённое к `hex`/`team`/`section` ([`GameScene::bodies`]).
    pub(in crate::level::scene) placements: Vec<PopulationPlacement>,
    /// Кеш клипов прохода: сцена продлевает им свой ([`LevelData::clip_caches`]), чтобы смена класса оружия (`GameScene::reread_weapon_class`) не перечитывала `.SKEL` с диска.
    pub(in crate::level::scene) clip_caches: ClipCaches,
    /// ⛔ `placements` и `characters` — РАЗНЫЕ нумерации: для индекса из [`Self::placements`] здесь индекс в [`Self::characters`] (`None` — тело не рисуется). Заполняется тем же циклом.
    /// Замер (`h_house` → `china_town`, конец хода): `placements=71`, `characters=68` — три торговца (`toru`, `samlee`, `doshi`) не рисуются, отрядный боец стоит в `placements[70]` и `characters[67]`:
    /// пуш `set_character_transform_override(70, …)` уходил в пустоту (логически шёл, фигурка стояла). На `h_house` (31/31, торговцев нет) перекоса нет — баг проявлялся только после перехода.
    /// Числа — в прежней нумерации (до общего реестра). Поле параллельно [`Self::placements`]; номера сущностей раздаёт [`seat_bodies`].
    pub(in crate::level::scene) drawn: Vec<Option<usize>>,
    /// Константы `Scripts/pol/unit_inv.txt` этой загрузки, чтобы [`GameScene::set_gait`] переоценивал гекс тела (`sub_583730`) без перечитывания. `None`, когда файл не загрузился (`Copy`-структура из одиннадцати `f32`, [`crate::logic::unit_inv::UnitInv`]).
    pub(in crate::level::scene) unit_inv: Option<unit_inv::UnitInv>,
    /// Разрешённые пулы клипов обоих блоков стоек по каждому телу, параллельно `placements`; `None` — тело без вида (техника, торговец, провал скина). [`GameScene::set_stance`] отдаёт их рендеру при приседании/вставании (`sub_449800`, [`BodyPools`]).
    pub(in crate::level::scene) stance_pools: Vec<Option<BodyPools>>,
    /// Таблицы предметов этой загрузки, которыми владеет сцена: носимый предмет хранит `sys_name` ([`crate::logic::carried`]), его разрешение нужно живыми на весь уровень.
    pub(in crate::level::scene) item_tables: ItemTables,
    /// `item_sets.txt` этого захода рядом с [`LevelData::item_tables`]: контейнер резолвится через него после загрузки (`Self::use_object_at_cursor`), скан bring-квеста — по имени набора (`crate::logic::bring::resolve_set_checks`).
    pub(in crate::level::scene) item_sets: ItemSets,
    /// Пороги уровней (`Scripts/Logic/levelups.txt`), с которыми созданы компоненты опыта расстановки; сцена держит их для начислений.
    pub(in crate::level::scene) level_thresholds: crate::logic::experience::LevelThresholds,
    /// Каждый `hold_model`, разрешённый в рисуемый вид, по нижнерегистровому логическому пути `.SKIN` ([`LevelData::prop_kinds`]).
    /// На уровень, а не на тело: одинаковое оружие у двух тел — ОДИН вид (кеш `resolve_character_kind`), а копия на тело не отвечала бы за перенесённый предмет.
    pub(in crate::level::scene) prop_kinds: BTreeMap<String, usize>,
    /// Каждый разрешённый вид (тело, предмет, облик) по ключу кеша `resolve_character_kind` — нижнерегистровому логическому пути `.SKIN`. Номера — в общей нумерации видов уровня ([`ScriptedSpawn::kind_base`]); сцена держит это [`LevelData::kind_keys`], чтобы скриптовый проход сводил уже известную модель к её виду.
    pub(in crate::level::scene) kind_keys: BTreeMap<String, usize>,
    /// Облики людей по `sys_name` ([`LevelData::person_skin_kinds`]).
    pub(in crate::level::scene) person_skin_kinds: BTreeMap<String, [Option<usize>; 6]>,
    /// `alignment.txt`: ИИ спрашивает его каждый кадр каждого хода компьютера ([`World::alignment`]).
    pub(in crate::level::scene) alignment: alignment::Alignment,
    /// `panic.txt` ([`LevelData::panic_table`]).
    pub(in crate::level::scene) panic_table: panic::PanicTable,
    /// Ассортимент каждого посаженного торговца — бросок [`crate::logic::trade::assortment`] из [`populate_into_with_difficulty`], ключ — индексы [`Self::placements`]
    /// (перекладывается, когда приехавший отряд фильтрует/переупорядочивает население; см. [`load_population`]).
    pub(in crate::level::scene) trader_stock: BTreeMap<usize, Vec<carried::Carried>>,
    /// Общий список сущностей этой загрузки: запись на каждое тело из [`Self::placements`], нагрузка — индекс тела.
    /// Порядок итогового списка (сначала приехавший отряд, потом население): у движка к проходу расстановки отряд в реестре уже лежит (блок реестра в [`load_population`]).
    pub(in crate::level::scene) entities: registry::Registry<usize>,
    /// Загрузка из сейва: тела построены из файла, а не расстановкой ([`restore_population`]).
    /// `Some` — сажать не по [`Self::entities`], а по номерам сейва.
    pub(in crate::level::scene) restored: Option<RestoredSeats>,
}

/// План загрузки из сейва: тела куска `entities` и трупы куска `corpses` ([`crate::logic::saves`]).
#[derive(Clone, Copy)]
pub(in crate::level::scene) struct RestorePlan<'a> {
    pub(in crate::level::scene) bodies: &'a [crate::logic::saves::SaveBody],
    pub(in crate::level::scene) corpses: &'a [crate::logic::saves::SaveCorpse],
}

/// Как садить тела, построенные из сейва: первые `bodies.len()` мест [`PopulationAssembly::placements`]
/// — тела в свои номера, за ними — трупы без записи ([`crate::logic::saves::SaveCorpse::orphaned`]).
pub(in crate::level::scene) struct RestoredSeats {
    pub(in crate::level::scene) bodies: Vec<RestoredSeat>,
    pub(in crate::level::scene) corpses: Vec<crate::logic::saves::SaveCorpse>,
}

/// Реестровая половина тела сейва: всё, кроме места ([`crate::logic::saves::SaveBody`]).
pub(in crate::level::scene) struct RestoredSeat {
    pub(in crate::level::scene) number: usize,
    pub(in crate::level::scene) word: u32,
    pub(in crate::level::scene) carrier: Option<usize>,
    pub(in crate::level::scene) player_aboard: u32,
    pub(in crate::level::scene) crew_count: u32,
    pub(in crate::level::scene) crew_driver: Option<usize>,
    pub(in crate::level::scene) stock: Option<Vec<carried::Carried>>,
    pub(in crate::level::scene) death_strategy: crate::logic::death::DeathStrategy,
}

/// `Scripts/Spawn/ai.txt` (вне `Scripts/Logic/`, как спавн-таблицы).
pub(in crate::level::scene) const AI_TABLE_LOGICAL_PATH: &str = "Scripts/Spawn/ai.txt";

/// Граф фракций.
pub(in crate::level::scene) const ALIGNMENT_LOGICAL_PATH: &str = "Scripts/Logic/alignment.txt";

/// Распределение «мораль → состояние паники».
pub(in crate::level::scene) const PANIC_LOGICAL_PATH: &str = "Scripts/Logic/panic.txt";

/// Читает поставочную таблицу через оверлеи ассетов или диагностирует причину.
/// У таблиц ИИ нет своего загрузчика (модули разбирают БАЙТЫ, чтобы тесты не трогали диск); отсутствие файла — диагностика, а не провал уровня.
pub(in crate::level::scene) fn read_table_bytes(
    assets: &Assets,
    logical: &str,
    diagnostics: &mut BTreeSet<String>,
) -> Option<Vec<u8>> {
    let path = assets.asset(logical);
    match std::fs::read(&path) {
        Ok(bytes) => Some(bytes),
        Err(error) => {
            diagnostics.insert(format!("population: {logical} unreadable ({error})"));
            None
        }
    }
}

/// Верхняя граница разового зерна клипа-ГСЧ на тело ([`Lehmer::next_below`]); заведомо ниже модуля генератора (`2^31 - 2`), `Lehmer::new` сам сворачивает любой `u32`.
pub(in crate::level::scene) const SEED_DRAW_RANGE: u32 = 1_000_000_000;

/// Все MOVE-галочки маски скрытого движения включены: для [`GameScene::debug_set_hidden_movement`], чтобы СМОТРЕТЬ ход ИИ, а не получать его мгновенно.
#[allow(dead_code)]
/// Выбор дефолта — [`TurnState::hidden_movement_checkboxes`]. SHOOT-биты намеренно отсутствуют: сопоставитель их не читает (`crate::logic::hidden_movement`, это дефект поставки, а не пропуск).
pub(in crate::level::scene) const ALL_MOVES_SHOWN: u32 = hidden_movement::ENEMY_MOVE
    | hidden_movement::FRIEND_MOVE
    | hidden_movement::NEUTRAL_MOVE
    | hidden_movement::CIVILIAN_VEHICLE_MOVE
    | hidden_movement::CIVILIAN_HUMAN_MOVE;

/// Три данные-управляемых члена формулы выстрела, снятые с записей стрелка.
/// `sub_527930` читает их сам: угол конуса — `WeaponInfo+0x98` (`0x527985 movss xmm0,[eax+0x98]`, колонка `max_scatter`, дефолт `10.0f`), спад точности — `falloff_level` патрона (`ammo+0x7C`, загрузчик `sub_53DE10`),
/// спад урона — код доп. урона боеприпаса через manager+52 / bullet+52 в коэффициент `sub_584750`.
pub(in crate::level::scene) struct ShotFormula {
    pub(in crate::level::scene) cone_angle_degrees: f32,
    pub(in crate::level::scene) accuracy_falloff: f32,
}

/// Разрешает [`ShotFormula`] по оружию и загруженному патрону. Без патрона оригинал до формулы не доходит (`sub_528330` отказывает пустому магазину): нейтральная пара (1.0 / 0.0) лишь держит формулу осмысленной, конус берётся с оружия.
pub(in crate::level::scene) fn shot_formula(
    weapon: &crate::logic::items::WeaponInfo,
    ammo: Option<&crate::logic::items::AmmoInfo>,
) -> ShotFormula {
    ShotFormula {
        cone_angle_degrees: attack::cone_angle_degrees(weapon),
        accuracy_falloff: attack::accuracy_falloff(ammo),
    }
}

/// ⛔ Игрой НЕ используется — только проверки с известным потоком на карте (`Lehmer::new(level_population_seed("h_house"))`).
/// Зерно из хеша имени уровня было выдумкой порта; движок сеет целочисленный поток `time64(NULL)` в таблице статической инициализации (`crate::logic::rng`), и игра заводит [`Lehmer::at_wall_clock`], один на запуск.
#[cfg_attr(not(test), allow(dead_code))]
pub(in crate::level::scene) fn level_population_seed(level_name: &str) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in level_name.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

/// Параметры СЦЕНАРНОГО прохода заселения (`spawnz(X)`) сверх загрузки уровня: превращают
/// [`load_population`] из слота 11 спавнера (`sub_54DD60`, загрузка уровня) в слот 12
/// (`sub_54B490`, зовёт `PoL::SpawnAct::execute`) — входы различаются только фазой выбора и списком
/// правил.
/// # Заселение уровня ([`load_population`]; док стоит здесь)
/// Каждое тело `crate::logic::spawn_runtime::populate` превращается в [`PlacedCharacterInstance`]
/// поверх [`CharacterKindInput`]. ОДИН проход спавна с фазой кампании (`0` без `-phase`): загрузчик
/// доходит до слота 11 `sub_54DD60`, он один раз (`0x54E294`) зовёт `sub_549BC0(builder, rules,
/// zoneMap, dword_70FD68)` ({ПСК} `sub_54DD60`; {ДАН} синглтон `dword_70FD74` зовётся слотом 11
/// только из `sub_50C4C0:215`). Проход тянет из ГСЧ уровня ([`level_population_seed`]) и заполняет
/// [`Occupancy`], из которой отряд `crate::logic::squad::land` УЖЕ брал: приехавший отряд садится
/// ДО прохода (`{ДИЗ}`: `0x54E267` против `0x54E294`) — результат детерминирован по уровню и фазе.
/// ⛔ Второй проход с `phase == -1` перед ним был багом (на `h_house` 21 враг вместо 7): `-1` —
/// литерал слота 12 (`sub_54B490`, `PoL::SpawnAct` = `spawnz(X)`), в `sub_54AA10` он выбирает
/// строки с ПУСТОЙ фазой ([`crate::logic::spawn_runtime::phase_matches`]); «фаза N» и «пустая фаза»
/// не пересекаются и покрывают таблицу — два прохода ставили ВСЮ (`7 + 14 = 21`; по корпусу 118
/// лишних тел, 100 враждебных). Строки с пустой фазой ставит только скрипт.
/// [`Section::People`] и [`Section::Vehicles`] рисуются одним путём скинового меша (машина, дрон,
/// ворота — модель с семью действиями, `Scripts/species/vehicle.txt`, [`resolve_vehicle_body`]);
/// [`Section::Traders`] пропускаются (скина/вида нет). Тело с неразрешённой цепочкой
/// skin/species/clip пропускается с диагностикой ([`PopulationAssembly::summary`]). Класс оружия —
/// из ЖИВОГО инвентаря ([`GameScene::active_held_item`], один ответ для обеих половин
/// `sub_548020`), не из колонок спавна: боец, нанятый на другой карте, приезжает с пустым
/// `SquadMember::items`. Курс — [`crate::logic::spawn_runtime::PlacedCharacter::facing_degrees`]
/// как есть: час циферблата — угол в токенизаторе `direction`
/// (`crate::logic::spawn_runtime::parse_direction_arcs`, `sub_54A140`: `-(h + 6) * 30`), повторная
/// конверсия дала бы «нет данных» отрядного бойца как двенадцать часов.
/// # Перенос отряда
/// `incoming` — `Some` на каждой загрузке [`GameScene::go_through_exit`]. При `Some`: собственные
/// строки `team == "player"` уровня выпадают из населения ([`Squad::is_member`], иначе отряд
/// задвоился бы); отряд ставится на клетки перехода ([`crate::logic::squad::land`]) ДО обычного
/// прохода из той же [`Occupancy`]: `{ДИЗ}` `sub_54DD60` `0x54E267` шлёт событие 1
/// (`UsualLevelEnter`, `sub_5107C0` лишь пересаживает существующие тела), и только `0x54E294` зовёт
/// `sub_549BC0`; приехавшие идут в тот же цикл видов ПЕРВЫМИ; [`PopulationAssembly::squad`] — тот
/// же [`Squad`]. При `None` население не меняется (`team == "player"` — обычная строка),
/// [`PopulationAssembly::squad`] ФОРМИРУЕТСЯ из них ([`Squad::form`]).
/// # `-give`
/// ⚠️ Отладочный шов порта без оригинала ([`crate::core::cli::LaunchOptions::give`]). `give`
/// ([`DebugOptions::give`]) разрешается один раз по [`ItemTables`] ([`hold::resolve_holdable`], НЕ
/// `hold::resolve`: его порядок таблиц отдаёт `fiery_grenade` как ПАТРОН). Телам с `hands`
/// ([`hold::held_item`]) `Some` подставляется предмет перед выбором колонки матрицы видов и пропа
/// `.SKIN`, чтобы обе половины `sub_548020` (`hold`) видели подмену; без разрешившихся `hands` тело
/// не трогается; неразрешимое `give` диагностируется один раз и ведёт себя как `None`. Подмена
/// доходит и до ИНВЕНТАРЯ (боевой слой читает [`PopulationPlacement::inventory`]; выстрел и бросок
/// — [`GameScene::active_item_slot`] = карман [`crate::logic::death::Group::Hands`]): карман
/// очищается ([`crate::logic::death::Inventory::drain_group`]) и получает выданный предмет; вид
/// [`carried::Carried`] — из [`crate::logic::items::ItemKind`] от `hold::resolve`
/// ([`carried::Carried::from_kind`]; оружие ПУСТОЕ). Имя без вида (`equipment.txt` `type = -`:
/// ключи, кейсы) диагностируется, меняется только модель в руках.
pub(in crate::level::scene) struct ScriptedSpawn<'a> {
    /// `sys_id` из акта: `SpawnOnlyWithSysId(X)` плюс литерал фазы `-1` — весь набор правил (`crate::logic::spawn_runtime::spawn_by_sys_id`).
    pub(in crate::level::scene) sys_id: &'a str,
    /// ЖИВАЯ занятость карты ([`GameScene::live_occupancy`]): посаженное скриптом тело не садится на гекс, где кто-то стоит.
    pub(in crate::level::scene) occupied: Occupancy,
    /// Строки, дописанные к таблице спавна карты только на этот проход. В игре пусто; полигон (`tests/arena`) сажает так стрелка и цель, которых в таблице этой карты нет ([`GameScene::debug_spawn_row`]).
    pub(in crate::level::scene) extra_rows: &'a [crate::logic::spawn::SpawnEntry],
    /// {РЕШ YOLO} Ставить ТОЛЬКО [`Self::extra_rows`], без строк таблицы карты: водитель безоружной машины ([`crate::logic::dismount`]) берёт строку бойца, чей `sys_id` на карте может стоять и в строках с пустой фазой (`specops` на `h_house` — семь тел). В игре `false`.
    pub(in crate::level::scene) only_extra_rows: bool,
    /// Виды, уже известные уровню ([`LevelData::kind_keys`]): проход сводит к ним знакомые модели, а не разбирает `.SKIN` и текстуры второй раз.
    pub(in crate::level::scene) kind_keys: &'a BTreeMap<String, usize>,
    /// Сколько видов у уровня уже есть ([`crate::level::gpu::PreparedLevel::character_kinds`]): первый новый вид прохода получит этот номер.
    pub(in crate::level::scene) kind_base: usize,
    /// Кеш клипов сцены ([`LevelData::clip_caches`]): проход начинает с уже разобранного.
    pub(in crate::level::scene) clip_caches: &'a ClipCaches,
    /// Таблицы заселения, прочитанные первым скриптовым проходом карты ([`LevelData::population_tables`]).
    pub(in crate::level::scene) tables: &'a mut PopulationTablesCache,
}

/// Таблицы заселения скриптового прохода, прочитанные ОДИН раз на карту. Пак и правка данных за время карты не меняются, а `_bus_turn.act` зовёт `spawnz` каждый ход — без кеша каждый вызов заново распаковывал и разбирал люди/предметы/ИИ/фракции/панику/локализацию/шейдер видов.
/// Диагностика чтения хранится рядом и отдаётся каждому проходу, как если бы он читал сам.
#[derive(Default)]
pub(in crate::level::scene) struct PopulationTablesCache {
    loaded: Option<(Option<PopulationTables>, BTreeSet<String>)>,
}

impl PopulationTablesCache {
    /// Таблицы карты `level_name` без подмены `-give` (скриптовый проход её не знает): из кеша, при первом вызове — чтением.
    fn get_or_load(
        &mut self,
        assets: &Assets,
        level_name: &str,
        diagnostics: &mut BTreeSet<String>,
    ) -> Option<PopulationTables> {
        let (tables, notes) = self.loaded.get_or_insert_with(|| {
            let mut notes = BTreeSet::new();
            let tables = PopulationTables::load(assets, level_name, None, &mut notes);
            (tables, notes)
        });
        diagnostics.extend(notes.iter().cloned());
        tables.clone()
    }
}

/// Один вызов заселения: окружение загрузки и приёмники, которые вызов дополняет. Генератор приходит снаружи: у движка он один на процесс (`crate::logic::rng`), его несёт сцена через все загрузки.
pub(in crate::level::scene) struct PopulationRequest<'a> {
    pub(in crate::level::scene) assets: &'a Assets,
    pub(in crate::level::scene) level_name: &'a str,
    pub(in crate::level::scene) grid: &'a Grid,
    pub(in crate::level::scene) phase: i32,
    pub(in crate::level::scene) incoming: Option<&'a Incoming>,
    pub(in crate::level::scene) give: Option<&'a str>,
    pub(in crate::level::scene) system_config: &'a SystemConfig,
    pub(in crate::level::scene) scripted: Option<ScriptedSpawn<'a>>,
    pub(in crate::level::scene) rng: &'a mut Lehmer,
    pub(in crate::level::scene) diagnostics: &'a mut BTreeSet<String>,
    /// Живой реестр запуска, из которого снимаются ТЕЛА приехавшего отряда ([`SquadMember::body`](crate::logic::squad::SquadMember::body) — номера слота этого реестра; держатель — `super::entities`).
    pub(in crate::level::scene) registry: &'a registry::Registry<Body>,
    /// Живой синглтон убитых — формула сложности читает из него killed (Count, find-or-create), правила 2/3 цепочки — поимённые вето героев и торговцев.
    pub(in crate::level::scene) kills: &'a mut crate::logic::kills::Kills,
    /// «Сколько уже живёт» — счёт реестра НА МОМЕНТ события 4 (до сноса захода), снятый вызывающим (`spawn_bar_total`); на скриптовом проходе полосы нет.
    pub(in crate::level::scene) living_at_spawn_start: i32,
    /// Приёмник полосы второй половины.
    pub(in crate::level::scene) progress: LoadProgressSink<'a>,
    /// Загрузка из сейва: тела строятся из файла, расстановки нет ([`restore_population`]).
    pub(in crate::level::scene) restore: Option<RestorePlan<'a>>,
}

/// Таблицы, которые заселение читает один раз: люди и техника, спавн, шейдер видов, предметы, ИИ, фракции и паника.
#[derive(Clone)]
struct PopulationTables {
    people: PeopleTables,
    level_thresholds: crate::logic::experience::LevelThresholds,
    locale2: crate::data::locale2::Locale2,
    table: crate::logic::spawn::SpawnTable,
    units_shader: ShaderFile,
    item_tables: ItemTables,
    item_sets: ItemSets,
    give_override: Option<hold::HeldItem>,
    give_carried: Option<carried::Carried>,
    unit_inv: Option<unit_inv::UnitInv>,
    ai_table: ai_table::AiTable,
    alignment_graph: alignment::Alignment,
    panic_table: panic::PanicTable,
}

/// Итог развилки «приехали / своя карта»: тела, ключи товара и перенумерация — одним типом, чтобы тройку было видно по имени, а не по трём строкам аннотации.
type SeatedBodies = (
    Vec<PlacedCharacter>,
    BTreeMap<usize, Vec<carried::Carried>>,
    Vec<Option<usize>>,
);

impl PopulationTables {
    /// Читает все таблицы заселения; `None` — без людей, спавн-таблицы или шейдера видов населения нет вовсе (причина уже записана в `diagnostics`). Генератор не трогает.
    fn load(
        assets: &Assets,
        level_name: &str,
        give: Option<&str>,
        diagnostics: &mut BTreeSet<String>,
    ) -> Option<Self> {
        let people = match PeopleTables::load(assets) {
            Ok(people) => people,
            Err(error) => {
                diagnostics.insert(format!("no population: {error}"));
                return None;
            }
        };
        // Пороги уровней `Scripts/Logic/levelups.txt` ≙ синглтон `sub_52BA60` (`sub_524FB0` читает файл
        // по имени из `{ДАН 0x703800}`, строка за строкой в int). Нечитаемый файл — диагностика и
        // единственный порог 0 (у всех уровень 0, повышение не приходит).
        let level_thresholds = match assets
            .asset_bytes("scripts/logic/levelups.txt")
            .map_err(|error| format!("scripts/logic/levelups.txt: {error}"))
            .and_then(|bytes| crate::logic::experience::LevelThresholds::parse(&bytes))
        {
            Ok(thresholds) => thresholds,
            Err(error) => {
                diagnostics.insert(format!("population: levelups.txt unreadable ({error})"));
                crate::logic::experience::LevelThresholds::parse(b"0").expect("порог 0 читается")
            }
        };
        // Биография для `HeroInfoScreen` живёт в ОВЕРЛЕЕ, а не в таблице: колонка `description` в `people.txt` — `-` во всех 166 строках (замер), настоящий текст — `people.<sys_name>.description` в `Scripts/pol/locale2.txt` (317 ключей `people.*`). `PeopleTables::localize` нарочно не вливает его в `PersonInfo::description` (экрана для него не было); теперь экран есть, и его загрузчик читает оверлей напрямую, как та пометка и предписывала.
        let locale2 = crate::data::locale2::Locale2::load_or_empty(assets);
        let table = match load_spawn_table(assets, level_name) {
            Ok(table) => table,
            Err(error) => {
                diagnostics.insert(format!("no population: cannot read spawn table: {error}"));
                return None;
            }
        };
        let units_shader_bytes = match assets.environment_shader_bytes(UNITS_SHADER_PATH) {
            Ok(bytes) => bytes,
            Err(error) => {
                diagnostics.insert(format!("no population: {UNITS_SHADER_PATH}: {error}"));
                return None;
            }
        };
        let units_shader = match ShaderFile::parse_bytes(&units_shader_bytes) {
            Ok(shader) => shader,
            Err(error) => {
                diagnostics.insert(format!("no population: {UNITS_SHADER_PATH}: {error}"));
                return None;
            }
        };
        // Что тело держит в руках, решает, из какой КОЛОНКИ `species/*.txt` берутся его клипы (`crate::logic::hold`). Таблица, которая не грузится, диагностируется и заменяется пустой, уровень не падает: тогда каждое тело разрешается в `hold::EMPTY_HANDS_CLASS` — поведение порта до появления класса.
        let item_tables = match ItemTables::load(assets) {
            Ok(tables) => tables,
            Err(error) => {
                diagnostics.insert(format!(
                    "population: item tables unreadable ({error}); every body falls back to \
                 {:?} animations",
                    hold::EMPTY_HANDS_CLASS
                ));
                ItemTables::default()
            }
        };
        // Ячейка `hands` таблицы спавна называет НАБОР `item_sets.txt`, а не предмет напрямую (замер — в доке `crate::logic::hold::hands_item_name`): без наборов ни одно тело не разрешает оружие, поэтому нечитаемый файл диагностируется так же.
        let item_sets = match ItemSets::load(assets) {
            Ok(sets) => sets,
            Err(error) => {
                diagnostics.insert(format!(
                    "population: item_sets.txt unreadable ({error}); every body falls back to \
                 {:?} animations",
                    hold::EMPTY_HANDS_CLASS
                ));
                ItemSets::default()
            }
        };
        let (give_override, give_carried) = Self::resolve_give(give, &item_tables, diagnostics);
        // `Scripts/pol/unit_inv.txt`: своя форма файла, вне `Scripts/Logic/` (`logic::unit_inv`). Отсутствие/неразбор — диагностика, как у таблиц выше; тогда `movement` всех расстановок `None`.
        let unit_inv = match unit_inv::load(assets) {
            Ok(load) => Some(load.inv),
            Err(error) => {
                diagnostics.insert(format!(
                    "population: unit_inv.txt unreadable ({error}); movement points unavailable"
                ));
                None
            }
        };

        let (ai_table, alignment_graph, panic_table) = Self::load_ai_tables(assets, diagnostics);
        Some(Self {
            people,
            level_thresholds,
            locale2,
            table,
            units_shader,
            item_tables,
            item_sets,
            give_override,
            give_carried,
            unit_inv,
            ai_table,
            alignment_graph,
            panic_table,
        })
    }

    /// `-give`: подмена предмета в руках — разрешённый предмет и его вид в инвентаре. Диагностика
    /// неразрешимого имени и вида без инвентарного предмета пишется здесь.
    fn resolve_give(
        give: Option<&str>,
        item_tables: &ItemTables,
        diagnostics: &mut BTreeSet<String>,
    ) -> (Option<hold::HeldItem>, Option<carried::Carried>) {
        // `-give <sys_name>`: разрешается ОДИН раз здесь, по тем же `item_tables`, по которым разрешается слот `hands` каждого тела (правило подстановки — в разделе «`-give`» доки функции, зачем флаг — в `crate::core::cli::LaunchOptions::give`). `None` — флага нет или названное имя не разрешается нигде; их различают ниже, чтобы второе диагностировалось, а не молча ничего не делало.
        // НЕ `hold::resolve`: его ход через `ItemTables::kind_of` отвечает `Ammo` для `fiery_grenade` (есть в обеих таблицах), а в `ammunition.txt` нет колонок `hold_model`/`hold_type`, и `-give fiery_grenade` положил бы в руку ПАТРОН. `resolve_holdable` пробует ровно три таблицы, названные диагностикой ниже.
        let give_override = give.and_then(|name| hold::resolve_holdable(item_tables, name));
        if let Some(name) = give {
            if give_override.is_none() {
                diagnostics.insert(format!(
                    "-give {name:?}: not a known item sys_name (checked weapons.txt/grenades.txt/\
                 equipment.txt); every armed body keeps its own original weapon"
                ));
            }
        }
        // ВТОРАЯ половина подмены `give`: предмет, который ляжет в руки как `carried::Carried`, не
        // только как модель (раздел «Подмена доходит и до ИНВЕНТАРЯ» в доке функции); собирается раз на
        // уровень из той же `item_tables`, вид — из `HeldItem::kind` (таблица, где `hold::resolve`
        // нашёл имя).
        let give_carried = give_override
            .as_ref()
            .and_then(|item| carried::Carried::from_kind(&item.sys_name, item.kind, item_tables));
        if let Some(item) = give_override.as_ref() {
            if give_carried.is_none() {
                diagnostics.insert(format!(
                "-give {:?}: {:?} carries no inventory item kind (equipment.txt `type = -`: keys, \
                 cases); armed bodies show it in hand but their hands stay as the spawn table \
                 filled them",
                item.sys_name, item.kind
            ));
            }
        }
        (give_override, give_carried)
    }

    /// Таблицы ИИ, графа фракций и паники — каждая необязательна, нечитаемая диагностируется.
    fn load_ai_tables(
        assets: &Assets,
        diagnostics: &mut BTreeSet<String>,
    ) -> (ai_table::AiTable, alignment::Alignment, panic::PanicTable) {
        // Таблицы ИИ, графа фракций и паники: каждая необязательна — без них уровень грузится, тела вне фракций (ничей не враг, ни одна сторона компьютера не атакует) и спокойны.
        let ai_table = read_table_bytes(assets, AI_TABLE_LOGICAL_PATH, diagnostics)
            .and_then(|bytes| match ai_table::AiTable::parse(&bytes) {
                Ok(table) => Some(table),
                Err(error) => {
                    diagnostics.insert(format!("population: {AI_TABLE_LOGICAL_PATH}: {error}"));
                    None
                }
            })
            .unwrap_or_default();
        let alignment_graph = read_table_bytes(assets, ALIGNMENT_LOGICAL_PATH, diagnostics)
            .and_then(|bytes| match alignment::Alignment::parse(&bytes) {
                Ok(graph) => Some(graph),
                Err(error) => {
                    diagnostics.insert(format!("population: {ALIGNMENT_LOGICAL_PATH}: {error}"));
                    None
                }
            })
            .unwrap_or_default();
        let panic_table = read_table_bytes(assets, PANIC_LOGICAL_PATH, diagnostics)
            .and_then(|bytes| match panic::PanicTable::parse(&bytes) {
                Ok(table) => Some(table),
                Err(error) => {
                    diagnostics.insert(format!("population: {PANIC_LOGICAL_PATH}: {error}"));
                    None
                }
            })
            .unwrap_or_default();
        (ai_table, alignment_graph, panic_table)
    }
}

/// Отряд, который едет дальше без расстановки (`incoming`), либо пустой.
fn carried_squad(incoming: Option<&Incoming>) -> Squad {
    incoming.map_or_else(Squad::default, |value| value.squad.clone())
}

/// Результат заселения без тел: деградировавшая загрузка с отрядом `squad`.
fn empty_assembly(squad: Squad) -> PopulationAssembly {
    PopulationAssembly {
        kinds: Vec::new(),
        characters: Vec::new(),
        summary: "none".to_owned(),
        squad,
        placements: Vec::new(),
        drawn: Vec::new(),
        // Тел не поставлено вовсе, так что пересчитывать цену гексов некому (см. `PopulationAssembly::unit_inv`).
        unit_inv: None,
        stance_pools: Vec::new(),
        item_tables: ItemTables::default(),
        item_sets: ItemSets::default(),
        level_thresholds: crate::logic::experience::LevelThresholds::parse(b"0")
            .expect("порог 0 читается"),
        prop_kinds: BTreeMap::new(),
        kind_keys: BTreeMap::new(),
        person_skin_kinds: BTreeMap::new(),
        alignment: alignment::Alignment::default(),
        panic_table: panic::PanicTable::default(),
        trader_stock: BTreeMap::new(),
        // Ни одного тела не поставлено -- регистрировать нечего.
        entities: registry::Registry::new(),
        clip_caches: ClipCaches::default(),
        // ⛔ Пустые списки ОБОЗНАЧАЮТ «привязку не трогать»: `zip` со списком членов отряда в
        // посадке конструктора оборвётся сразу, номера [`SquadMember::body`] останутся при бойцах
        // (тела пережили сносы захода и лежат в реестре; посадить на эту нечитаемую карту нечего).
        squad_member_bodies: Vec::new(),
        preassigned: BTreeMap::new(),
        unplaced_vehicles: Vec::new(),
        restored: None,
    }
}

/// Заселение уровня (полный док — над [`ScriptedSpawn`]).
pub(in crate::level::scene) fn load_population(
    request: PopulationRequest<'_>,
) -> PopulationAssembly {
    let PopulationRequest {
        assets,
        level_name,
        grid,
        phase,
        incoming,
        give,
        system_config,
        scripted,
        rng,
        diagnostics,
        registry,
        kills,
        living_at_spawn_start,
        progress,
        restore,
    } = request;
    if let Some(plan) = restore {
        return restore_population(
            assets,
            level_name,
            give,
            system_config,
            carried_squad(incoming),
            plan,
            rng,
            diagnostics,
        );
    }
    // U7: полоса второй половины живёт только на проходе ЗАГРУЗКИ уровня (slot 11).
    let bar = scripted.is_none();
    if bar {
        // `0x50C649` — «игроки инициализированы», локально 0.1 → глобально 0.55, текста нет.
        progress(ProgressTick::Logic(LogicStage::PlayersReady, 0.1));
    }
    let mut scripted = scripted;
    let loaded = match scripted.as_mut() {
        // Скриптовый проход `give` не знает (вызывающий подаёт `None`), поэтому кеш таблиц карты ему подходит.
        Some(pass) => pass.tables.get_or_load(assets, level_name, diagnostics),
        None => PopulationTables::load(assets, level_name, give, diagnostics),
    };
    let Some(mut tables) = loaded else {
        return empty_assembly(carried_squad(incoming));
    };
    // Сценарный проход приносит ЖИВУЮ занятость карты, загрузка уровня стартует с пустого набора ([`ScriptedSpawn`]). Генератор в обоих случаях один — переданный вызывающим (у движка один на процесс).
    let (scripted_sys_id, scripted_occupancy, known) = match scripted {
        Some(pass) => {
            if pass.only_extra_rows {
                tables.table.entries = pass.extra_rows.to_vec();
            } else {
                tables.table.entries.extend(pass.extra_rows.iter().cloned());
            }
            (
                Some(pass.sys_id),
                Some(pass.occupied),
                Some((pass.kind_keys, pass.kind_base, pass.clip_caches)),
            )
        }
        None => (None, None, None),
    };
    // ОДНА `Occupancy` на загрузку: посадка приехавшего отряда берёт из неё первой, единственный проход спавна заполняет остаток из ТОГО ЖЕ набора — никто не сядет на гекс другого.
    let mut occupied = scripted_occupancy.unwrap_or_else(|| Occupancy::new(grid.hexes.len()));
    // `sub_549F10` читает `game.type` и отдаёт `sub_50D980`, который масштабирует `quantity` каждой записи спавна ДО расстановки.
    // Читается здесь, чтобы комбо сложности экрана опций доходило до уровня; в поставочном `system.cfg` ключа нет, и стоковые данные дают `DEFAULT_GAME_TYPE` (2 = Hard), как регистрирует оригинал.
    // `SystemConfig::int` (а не `get_int().unwrap_or(...)`) падает в зарегистрированный дефолт `sub_4908A0`; `system_config` — параметр, не чтение с диска посреди загрузки ([`GameScene::load_from_bytes_with_trace_and_phase_and_incoming`]).
    // Сложность — поле КАМПАНИИ (`sub_549F10` = `return dword_70FD70`): новая игра взяла её из `game.type`, загрузка — из сейва; смена `game.type` посреди партии на расстановку не влияет. Кампании нет только у сцен без входа в игру (тесты, стенды) — тогда конфиг.
    let difficulty = Difficulty::from_config_int(
        crate::logic::campaign::peek(crate::logic::campaign::Campaign::difficulty)
            .map_or_else(|| system_config.int("game.type"), i64::from),
    );
    // ≙ `game.world.anispeed` (`0x441FE4`): скорость корневого движения ниже = `длина клипа / anispeed`, число обязано совпадать с `GameScene::anispeed` у рендерера.
    let anispeed = system_config.float("game.anispeed");
    // {РЕШ YOLO «Транспорт едет с отрядом»} Техника, которую заход не снёс, садится ПЕРВОЙ (ей нужен весь след); в вектор тел она идёт ПОСЛЕ людей, чтобы индексы `0..squad_landed` оставались индексами членов отряда. Без опции реестр техники отряда пуст и ветка ничего не делает.
    let (carried_vehicles, unplaced_vehicles) = land_carried_vehicles(
        grid,
        incoming,
        registry,
        &tables.people,
        &mut occupied,
        rng,
        diagnostics,
    );
    // {РЕШ YOLO} Экипаж увезённой машины встаёт на её клетку и остаётся внутри.
    let car_seats: BTreeMap<usize, (usize, f32)> = carried_vehicles
        .iter()
        .map(|(placed, slot)| (*slot, (placed.hex, placed.facing_degrees)))
        .collect();
    let mut landed = land_arrived_squad(
        grid,
        incoming,
        |member| {
            member
                .body
                .and_then(|body| registry.payload(body))
                .and_then(Body::carrier)
                .and_then(|carrier| car_seats.get(&carrier).copied())
        },
        &mut occupied,
        rng,
        diagnostics,
    );
    // {РЕШ YOLO «Сохранять машину»} Брошенные здесь машины занимают свои клетки до расстановки, как отряд.
    let parked_cars = if incoming.is_some() {
        seat_parked_cars(level_name, grid, &tables.people, &mut occupied, diagnostics)
    } else {
        Vec::new()
    };
    let squad_landed = landed.len();
    let vehicle_links: Vec<usize> = carried_vehicles.iter().map(|(_, slot)| *slot).collect();
    landed.extend(carried_vehicles.into_iter().map(|(placed, _)| placed));
    let (mut entities, teammates) = register_landed_squad(&landed);
    let spawn_pass = SpawnPassCtx {
        tables: &tables,
        grid,
        phase,
        difficulty,
        scripted_sys_id,
        teammates: &teammates,
        bar,
        living_at_spawn_start,
    };
    let SpawnPass {
        mut all_placed,
        trader_stock_all,
        mut pass_entities,
    } = spawn_pass.run(&mut occupied, rng, kills, diagnostics, progress);
    // {РЕШ YOLO} Машины, которые отряд увёз или бросил, дом второй раз не ставит; брошенные здесь садятся ПОСЛЕ населения в список (номера строк расстановки не сдвигаются).
    let mut suppressed = if incoming.is_some() {
        crate::logic::vehicle_memory::with(|memory| memory.suppressed_on(level_name))
    } else {
        BTreeMap::new()
    };
    let spawned = all_placed.len();
    for (placed, _, _) in &parked_cars {
        pass_entities.add(
            registry::EntityWord::created(registry::KIND_VEHICLE).with_team(
                crate::logic::spawn_runtime::team_byte_for(placed.section, &placed.team),
            ),
            all_placed.len(),
        );
        all_placed.push(placed.clone());
    }
    let squad = match incoming {
        Some(value) => value.squad.clone(),
        None => Squad::form(&all_placed),
    };
    let (placed_bodies, trader_stock, renumbered) = seat_bodies_in_final_order(
        incoming,
        landed,
        all_placed,
        trader_stock_all,
        &mut suppressed,
        spawned,
    );
    register_level_entities(&pass_entities, &renumbered, &placed_bodies, &mut entities);
    let mut placements = build_placements(&placed_bodies, &tables);
    let (carried_poses, squad_bodies) = arrived_squad_slots(incoming, &squad, &placements);
    restore_arrived_placements(incoming, registry, &squad_bodies, &mut placements);
    restore_arrived_stances(&squad_bodies, &carried_poses, &mut placements);
    restore_carried_vehicles(
        registry,
        level_name,
        squad_landed,
        &vehicle_links,
        &mut placements,
    );
    for (offset, (_, id, health)) in parked_cars.iter().enumerate() {
        let Some(index) = renumbered.get(spawned + offset).copied().flatten() else {
            continue;
        };
        let placement = &mut placements[index];
        placement.kept_car = Some(*id);
        if let (Some(live), Some(saved)) = (placement.health.as_mut(), *health) {
            live.current = saved.clamp(1, live.max);
        }
    }
    let (mut preassigned, squad_member_bodies) = squad_body_links(
        incoming,
        registry,
        &squad_bodies,
        &placed_bodies,
        squad_landed,
    );
    // Техника садится в СВОИ слоты, как люди: номер сущности переживает карту.
    for (offset, &slot) in vehicle_links.iter().enumerate() {
        preassigned.insert(squad_landed + offset, slot);
    }
    let trader_table = load_trader_table(assets, &placed_bodies, diagnostics);
    let mut drawing = BodyDrawing::new(assets, &tables, anispeed, placements.len());
    if let Some((kind_keys, kind_base, clip_caches)) = known {
        // Скриптовый проход продолжает нумерацию видов уровня и начинает с того, что уровень уже разобрал: знакомая модель получает свой прежний вид, а не второй.
        drawing.kind_base = kind_base;
        drawing.kind_cache = kind_keys.clone();
        drawing.clip_caches = clip_caches.clone();
    }
    // `.enumerate()` по тому же порядку `placed_bodies`, из которого собраны `placements`: так `walk_speed` пишется обратно в `placements[placement_index]` без второго ключа
    // (`hex`/`record` недостаточно уникальны: тела строки с `quantity > 1` делят `record`).
    for (placement_index, placed) in placed_bodies.iter().enumerate() {
        drawing.draw_body(
            placement_index,
            placed,
            &mut placements,
            trader_table.as_ref(),
            rng,
            diagnostics,
        );
    }
    restore_arrived_gaits(
        &squad_bodies,
        &carried_poses,
        &mut placements,
        &tables.unit_inv,
    );
    let summary = drawing.summary(&squad, squad_landed);
    let BodyDrawing {
        kinds,
        characters,
        drawn,
        stance_pools,
        prop_kinds,
        kind_cache,
        person_skin_kinds,
        clip_caches,
        ..
    } = drawing;
    let PopulationTables {
        level_thresholds,
        item_tables,
        item_sets,
        unit_inv,
        alignment_graph,
        panic_table,
        ..
    } = tables;
    PopulationAssembly {
        kinds,
        characters,
        summary,
        squad,
        squad_member_bodies,
        preassigned,
        unplaced_vehicles,
        placements,
        drawn,
        unit_inv,
        stance_pools,
        item_tables,
        item_sets,
        level_thresholds,
        prop_kinds,
        kind_keys: kind_cache,
        person_skin_kinds,
        alignment: alignment_graph,
        panic_table,
        trader_stock,
        entities,
        clip_caches,
        restored: None,
    }
}

/// Загрузка из сейва — как у оригинала: реестр сносится и строится только из файла (чтение куска
/// `logic_entities` в `sub_50EC10`, `sub_5174D0` на каждую запись), расстановки нет. Каждое тело
/// сейва рисуется тем же проходом видов, что тело расстановки ([`BodyDrawing::draw_body`]): строка
/// людей/техники/торговцев по его `sys_name`, облик и модель в руке — по его живому складу. Так
/// фигура всегда своего тела, а не того, что стояло бы на том же номере при свежей расстановке.
/// Трупы без записи (`CPOOL` оригинала) рисуются тем же проходом из строки людей и двух предметов,
/// решающих картинку; их показ кладёт [`GameScene::lay_restored_corpses`].
#[allow(clippy::too_many_arguments)]
fn restore_population(
    assets: &Assets,
    level_name: &str,
    give: Option<&str>,
    system_config: &SystemConfig,
    squad: Squad,
    plan: RestorePlan<'_>,
    rng: &mut Lehmer,
    diagnostics: &mut BTreeSet<String>,
) -> PopulationAssembly {
    let seats: Vec<RestoredSeat> = plan
        .bodies
        .iter()
        .map(|body| RestoredSeat {
            number: body.number,
            word: body.word,
            carrier: body.carrier,
            player_aboard: body.player_aboard,
            crew_count: body.crew_count,
            crew_driver: body.crew_driver,
            stock: body.stock.clone(),
            death_strategy: body.death_strategy,
        })
        .collect();
    // Труп с живой записью рисуется своим телом; отдельная фигура — только у осиротевших.
    let corpses: Vec<crate::logic::saves::SaveCorpse> = plan
        .corpses
        .iter()
        .filter(|corpse| corpse.orphaned)
        .cloned()
        .collect();
    let mut placements: Vec<PopulationPlacement> = plan
        .bodies
        .iter()
        .map(|body| {
            let mut placement = body.placement.clone();
            // Номер вида модели в руке — номер ПРОШЛОЙ сборки: проход видов назначит свой.
            placement.drawn_prop_kind = None;
            placement
        })
        .collect();
    let Some(tables) = PopulationTables::load(assets, level_name, give, diagnostics) else {
        // Без таблиц рисовать нечем: тела садятся без фигур (как деградировавшая загрузка).
        let mut assembly = empty_assembly(squad);
        assembly.drawn = vec![None; placements.len()];
        assembly.stance_pools = (0..placements.len()).map(|_| None).collect();
        assembly.placements = placements;
        assembly.restored = Some(RestoredSeats {
            bodies: seats,
            corpses: Vec::new(),
        });
        return assembly;
    };
    let anispeed = system_config.float("game.anispeed");
    let mut placed_bodies: Vec<PlacedCharacter> = plan
        .bodies
        .iter()
        .map(|body| placed_from_placement(&body.placement))
        .collect();
    for corpse in &corpses {
        let placed = PlacedCharacter {
            person: corpse.person.clone(),
            section: corpse.section,
            hex: 0,
            position: corpse.position,
            facing_degrees: corpse.facing_degrees,
            team: corpse.team.clone(),
            label: corpse.label.clone(),
            zone: corpse.zone.clone(),
            record: corpse.record,
            items: Vec::new(),
        };
        // Склад трупа для картинки: броня решает облик, предмет в руке — модель.
        let mut inventory: crate::logic::death::Inventory<carried::Carried> =
            crate::logic::death::Inventory::new();
        if let Some(armor) = corpse.armor.clone() {
            let _ = inventory.insert(crate::logic::death::Group::Body, armor);
        }
        if let Some(held) = corpse.held.clone() {
            let _ = inventory.insert(crate::logic::death::Group::Hands, held);
        }
        placements.push(build_fresh_placement(&placed, &tables, Some(inventory)));
        placed_bodies.push(placed);
    }
    let trader_table = load_trader_table(assets, &placed_bodies, diagnostics);
    let mut drawing = BodyDrawing::new(assets, &tables, anispeed, placements.len());
    for (placement_index, placed) in placed_bodies.iter().enumerate() {
        drawing.draw_body(
            placement_index,
            placed,
            &mut placements,
            trader_table.as_ref(),
            rng,
            diagnostics,
        );
    }
    let summary = format!("restored from save: {}", drawing.summary(&squad, 0));
    let BodyDrawing {
        kinds,
        characters,
        drawn,
        stance_pools,
        prop_kinds,
        kind_cache,
        person_skin_kinds,
        clip_caches,
        ..
    } = drawing;
    let PopulationTables {
        level_thresholds,
        item_tables,
        item_sets,
        unit_inv,
        alignment_graph,
        panic_table,
        ..
    } = tables;
    PopulationAssembly {
        kinds,
        characters,
        summary,
        squad,
        // Номера тел бойцов приходят с отрядом сейва — привязку не трогать.
        squad_member_bodies: Vec::new(),
        preassigned: BTreeMap::new(),
        unplaced_vehicles: Vec::new(),
        placements,
        drawn,
        unit_inv,
        stance_pools,
        item_tables,
        item_sets,
        level_thresholds,
        prop_kinds,
        kind_keys: kind_cache,
        person_skin_kinds,
        alignment: alignment_graph,
        panic_table,
        trader_stock: BTreeMap::new(),
        entities: registry::Registry::new(),
        clip_caches,
        restored: Some(RestoredSeats {
            bodies: seats,
            corpses,
        }),
    }
}

/// Строка расстановки, из которой рисуется тело сейва: имя, раздел, место и курс — его, предметы
/// берутся не из колонок, а из живого склада ([`BodyDrawing::draw_body`] читает склад места).
fn placed_from_placement(placement: &PopulationPlacement) -> PlacedCharacter {
    PlacedCharacter {
        person: placement.sys_name.clone(),
        section: placement.section,
        hex: placement.hex,
        position: placement.position,
        facing_degrees: placement.facing_degrees,
        team: placement.team.clone(),
        label: placement.label.clone(),
        zone: placement.spawn_zone.clone(),
        record: placement.record,
        items: Vec::new(),
    }
}

/// Приехавший отряд занимает клетки ДО прохода расстановки; генератор тот же, что уйдёт в расстановку.
fn land_arrived_squad(
    grid: &Grid,
    incoming: Option<&Incoming>,
    rider_hex: impl Fn(&crate::logic::squad::SquadMember) -> Option<(usize, f32)>,
    occupied: &mut Occupancy,
    rng: &mut Lehmer,
    diagnostics: &mut BTreeSet<String>,
) -> Vec<PlacedCharacter> {
    // Приехавший отряд занимает клетки ДО прохода расстановки. `{ДИЗ}` `sub_54DD60` (слот 11):
    // адреса от `sub_54DD60` говорят только про ПОРЯДОК двух рассылок:
    // ```asm
    // 0x0054e242  push 4                       ; событие 4 — размеры полосы загрузки
    // 0x0054e25b  call 0x50f660                ; разослать по шине
    // 0x0054e267  push 1                       ; событие 1 — UsualLevelEnter, ПЕРЕСАДКА ОТРЯДА
    // 0x0054e274  call 0x50f660                ; разослать по шине
    // 0x0054e294  call 0x549bc0                ; и ТОЛЬКО ТЕПЕРЬ расстановка населения
    // 0x0054e29b  push 5                       ; событие 5
    // ```
    // `{ДИЗ 0x5107C0…0x510A1E}` обработчик события 1 (`UsualLevelEnter`, слот 1, `0x5107C0`) —
    // другая функция: ни одного создания сущности; высаживает бойцов из техники, удаляет роботов и
    // чужих, каждому оставшемуся выбирает клетку и угол. `{ВЫВ}` у оригинала клетки входа достаются
    // отряду первыми, население садится вокруг: меняется только ПОРЯДОК (`occupied` и генератор те
    // же; когда `squad::land` заведёт генератор внутрь, посадка первой сдвинет поток жребиев).
    // `{ВЫВ}` порядок тел в списке — оттуда же: тела отряда СУЩЕСТВУЮТ к `0x54E294`, население ещё
    // нет, поэтому `placed_bodies` начинается с `landed`. ⚠️ Это `{ВЫВ}`, не `{ДИЗ}`: порядок
    // обхода живых тел не замерян (снят лишь порядок двух вызовов, `0x54E267` раньше `0x54E294`).
    // Расхождение возможно там, где порядок номеров влияет — сегодня только ключи `trader_stock`,
    // они пересчитываются (`a_traders_stock_still_belongs_to_the_trader_when_a_squad_arrives`).
    match incoming {
        Some(value) => {
            let landing_hexes = value
                .landing_point
                .map(|point| CrossingPoints::from_grid(grid).hexes(point).to_vec())
                .unwrap_or_default();
            // ⛔ `land` умеет сесть и без участка входа, но три причины пустого участка неразличимы,
            // а одна — ПОЛОМКА; разделить может только вызывающий (`landing_point` и
            // `diagnostics`): `None` + пуст — односторонний переход (7 из 87, свойство данных);
            // `Some(N)` + пуст — **точка входа объявлена, а сетка клеток не несёт — битые данные**;
            // `Some(N)` + непуст — норма.
            if let Some(point) = value.landing_point {
                if landing_hexes.is_empty() {
                    diagnostics.insert(format!(
                        "squad: точка входа {point} объявлена переходом, но `{}`.grid не несёт ни \
                         одной её клетки — отряд ({} чел.) сядет по запасному пути, у середины \
                         сетки",
                        grid.level,
                        value.squad.len()
                    ));
                }
            }
            // Генератор ТОТ ЖЕ, что уйдёт в расстановку ниже: `land` берёт из него клетку и угол каждому приехавшему (`{ДИЗ 0x51096F…0x5109F6}`, `squad::land`),
            // поэтому посадка первой сдвигает поток жребиев расстановки — у оригинала оба обработчика тянут из одной пары `.data`.
            let landed = squad::land_with_riders(
                &value.squad,
                grid,
                &landing_hexes,
                occupied,
                rng,
                rider_hex,
            );
            // ⛔ `land` обрывается, когда свободных клеток не осталось на ВСЕЙ сетке, и остаток отряда не приезжает (раздел «Что здесь — решение ПОРТА» её дока);
            // на поставочных данных недостижимо, но потерянные должны быть НАЗВАНЫ.
            if landed.len() < value.squad.len() {
                let lost: Vec<&str> = value
                    .squad
                    .members
                    .iter()
                    .skip(landed.len())
                    .map(|member| member.person.as_str())
                    .collect();
                diagnostics.insert(format!(
                    "squad: на `{}` не осталось свободных клеток — не приехали: {}",
                    grid.level,
                    lost.join(", ")
                ));
            }
            landed
        }
        None => Vec::new(),
    }
}

/// {РЕШ YOLO «Транспорт едет с отрядом»} Техника отряда, пережившая заход ([`level_enter_sweep`]), садится на участок входа ДО людей: ей нужен весь след (до 19 клеток), людям достаточно одной. Без опции заход вынес бы её, и реестр не несёт ни одной.
/// Возвращает посадочные строки в порядке слотов и СТАРЫЕ номера слотов, в которых они лежат. Кого не удалось посадить (на сетке нет места под след), того в списке нет, а запись реестра убирает вызывающий — тело не должно остаться «висящим» в реестре без места.
fn land_carried_vehicles(
    grid: &Grid,
    incoming: Option<&Incoming>,
    registry: &registry::Registry<Body>,
    people: &PeopleTables,
    occupied: &mut Occupancy,
    rng: &mut Lehmer,
    diagnostics: &mut BTreeSet<String>,
) -> (Vec<(PlacedCharacter, usize)>, Vec<usize>) {
    let Some(value) = incoming else {
        return (Vec::new(), Vec::new());
    };
    let carried: Vec<(usize, PlacedCharacter, usize)> = registry
        .walk(
            registry::KIND_VEHICLE,
            u32::from(registry::TEAM_PLAYER_SQUAD),
            registry::ANY_PLACE,
        )
        .filter(|(_, entry)| !entry.payload().placement().is_gone())
        .map(|(slot, entry)| {
            let placed = placed_from_placement(entry.payload().placement());
            let rings = people
                .tech
                .get(&placed.person)
                .map_or(0, |tech| tech.size.occupied_rings());
            (slot, placed, rings)
        })
        .collect();
    if carried.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let landing_hexes = landing_hexes_of(grid, value);
    let templates: Vec<(PlacedCharacter, usize)> = carried
        .iter()
        .map(|(_, placed, rings)| (placed.clone(), *rings))
        .collect();
    let landed = squad::land_vehicles(&templates, grid, &landing_hexes, occupied, rng);
    let (mut seated, mut lost) = (Vec::new(), Vec::new());
    for ((slot, placed, _), result) in carried.into_iter().zip(landed) {
        match result {
            Some(landed) => seated.push((landed, slot)),
            None => {
                diagnostics.insert(format!(
                    "squad: на `{}` нет места под след машины {} -- она не приехала",
                    grid.level, placed.person
                ));
                lost.push(slot);
            }
        }
    }
    (seated, lost)
}

/// Клетки участка входа, на который садится приехавший отряд; пуст, когда точка не объявлена (односторонний переход) или сетка клеток не несёт.
fn landing_hexes_of(grid: &Grid, incoming: &Incoming) -> Vec<usize> {
    incoming
        .landing_point
        .map(|point| CrossingPoints::from_grid(grid).hexes(point).to_vec())
        .unwrap_or_default()
}

/// Реестр уровня начинается ДО прохода расстановки, отряд в нём первым; имена для правила «не ставить тиммейта» снимаются с этого обхода.
fn register_landed_squad(landed: &[PlacedCharacter]) -> (registry::Registry<usize>, Vec<String>) {
    // (`sub_50BC40`): реестр уровня начинается ДО прохода расстановки, отряд в нём первым; конструктор `DoNotSpawnTeammateRule` снимает имена с ЭТОГО обхода (`begin(0x100, 4, 0x3B0000)` по реестру на момент загрузки).
    // Содержимое на поставочных данных то же, что список `landed` (записи `0..squad_landed`), но узел обязан быть «строка → маска».
    let mut entities: registry::Registry<usize> = registry::Registry::new();
    for (index, body) in landed.iter().enumerate() {
        // Приехавший боец — человек (`squad::land`); при YOLO «Транспорт едет с отрядом» за людьми идёт техника отряда ([`land_carried_vehicles`]).
        let kind = match body.section {
            Section::Vehicles => registry::KIND_VEHICLE,
            Section::People | Section::Traders => registry::KIND_PEOPLE,
        };
        entities.add(
            registry::EntityWord::created(kind).with_team(registry::TEAM_PLAYER_SQUAD),
            index,
        );
    }
    let teammates: Vec<String> = entities
        .walk(
            registry::KIND_PEOPLE,
            u32::from(registry::TEAM_PLAYER_SQUAD),
            registry::ANY_PLACE,
        )
        .map(|(_, entry)| landed[*entry.payload()].person.clone())
        .collect();
    (entities, teammates)
}

/// Что нужно единственному проходу спавна.
struct SpawnPassCtx<'a> {
    tables: &'a PopulationTables,
    grid: &'a Grid,
    phase: i32,
    difficulty: Difficulty,
    scripted_sys_id: Option<&'a str>,
    teammates: &'a [String],
    bar: bool,
    living_at_spawn_start: i32,
}

/// Результат прохода спавна: поставленные тела, их товар и реестр прохода.
struct SpawnPass {
    all_placed: Vec<PlacedCharacter>,
    trader_stock_all: BTreeMap<usize, Vec<carried::Carried>>,
    pass_entities: registry::Registry<usize>,
}

impl SpawnPassCtx<'_> {
    /// Единственный проход спавна загрузки (или скриптовый): полоса, расстановка, разворот товара торговцев.
    fn run(
        &self,
        occupied: &mut Occupancy,
        rng: &mut Lehmer,
        kills: &mut crate::logic::kills::Kills,
        diagnostics: &mut BTreeSet<String>,
        progress: LoadProgressSink<'_>,
    ) -> SpawnPass {
        let Self {
            tables,
            grid,
            phase,
            difficulty,
            scripted_sys_id,
            teammates,
            bar,
            living_at_spawn_start,
        } = *self;
        let PopulationTables {
            people,
            table,
            item_tables,
            ..
        } = tables;
        // Событие 4 «сколько всего» — `{ДИЗ sub_510530}`. Знаменатель = «сколько уже живёт» (счёт от вызывающего, снят ДО сноса) + «сколько ещё создадут» — сумма `quantity` строк секции,
        // прошедших фазовый фильтр ({ДИЗ sub_548490}: people/traders/vehicles, БЕЗ сложности и БЕЗ свободных клеток); суммирование машинное, с заворотом, по строке за раз, как `v3 += v11`.
        // Событие полосу не двигает и текста не несёт — только шаг.
        let mut spawn_bar = bar.then(crate::level::load_progress::SpawnBar::shipped);
        if let Some(bar) = spawn_bar.as_mut() {
            progress(ProgressTick::Logic(LogicStage::PrepareSpawn, 0.1));
            let payload = [Section::People, Section::Traders, Section::Vehicles].map(|section| {
                table
                    .entries
                    .iter()
                    .filter(|entry| entry.section == section && phase_matches(&entry.phase, phase))
                    .fold(0_i32, |sum, entry| sum.wrapping_add(entry.quantity as i32))
            });
            bar.set_total(crate::level::load_progress::spawn_bar_total(
                living_at_spawn_start,
                payload,
            ));
        }
        // ЕДИНСТВЕННЫЙ проход спавна загрузки — с фазой кампании: `sub_54DD60` (слот 11,
        // `sub_50C4C0:215`) один раз зовёт `sub_549BC0(builder, rules, zoneMap, dword_70FD68)` с
        // глобалом фазы, не сентинелом ({ПСК} `sub_54DD60`; {ДАН} синглтон `dword_70FD74` зовётся
        // слотом 11 только отсюда). ...или слот 12 (`sub_54B490`, `spawnz(X)`): та же таблица, сетка и
        // цикл посадки, но ФАЗА — литерал `-1` («строки только для скрипта») и правила
        // `SpawnOnlyWithSysId`; масштаба сложности и вето «убит раньше» тут нет — форма оригинала
        // (`crate::logic::spawn_runtime::spawn_by_sys_id`).
        let this_phase = match scripted_sys_id {
            Some(sys_id) => spawn_by_sys_id(table, grid, people, sys_id, rng, occupied),
            None => populate_into_with_difficulty(
                table, grid, people, phase, rng, occupied, difficulty,
                // (`sub_50BC40`, `DoNotSpawnTeammateRule`): имена — ОБХОДОМ РЕЕСТРА. `{ДИЗ 0x50C4C0:127}` `sub_50BC40(rule, 256, 4)`; конструктор правила
                // (`{ПСК 0x50BC40}`, подтверждён чтением) идёт `begin(256, 4, 0x3B0000)` по реестру на момент загрузки и складывает имена. Реестр заведён выше (отряд первым — `{ДИЗ 0x5107C0}`).
                teammates,
                // Счётчики убитых и поимённые вето — тот же синглтон, что читает и ДОПОЛНЯЕТ этот проход (Count — find-or-create, `{ДИЗ 0x579199}`).
                kills,
            ),
        };
        for problem in &this_phase.problems {
            diagnostics.insert(format!("population: {problem}"));
        }
        // `trader_stock` ключуется индексом посаженного тела в том же списке, во что превращается `all_placed`: при единственном проходе это его собственная нумерация.
        // Ролл разворачивается в ОТДЕЛЬНЫЕ ЭКЗЕМПЛЯРЫ здесь: `TraderThingFactory` (внутренний `do/while` `sub_548730`) создаёт `count` отдельных `Thing`, иначе проданное терялось (D22).
        // Заводское заполнение одного экземпляра — `carried_for_stock` (пустой ствол, полная обойма; [`crate::logic::trade::assortment`]); предмет без имени в таблицах не создаётся (у оригинала нет объекта без `ThingInfo`).
        let trader_stock_all: BTreeMap<usize, Vec<carried::Carried>> = this_phase
            .trader_stock
            .into_iter()
            .map(|(index, rolled)| {
                let items = rolled
                    .into_iter()
                    .flat_map(|entry| {
                        let factory = carried_for_stock(&entry, item_tables);
                        (0..entry.count).filter_map(move |_| factory.clone())
                    })
                    .collect();
                (index, items)
            })
            .collect();
        let all_placed: Vec<PlacedCharacter> = this_phase.placed;
        // Событие 3 на КАЖДОЕ поставленное тело — единственный движитель полосы (`current += step`,
        // показывается НОВОЕ current); тики идут в порядке посадки, броски генератора не тратят,
        // поэтому «после прохода» и «между телами» дают те же доли. Замыкание — `lgc_init_entities`
        // (0.91) и финальная 1.0, обе МИМО бара `[0.1, 0.9]`, прямо на внешний ({ПСК sub_50C4C0}).
        if let Some(bar) = spawn_bar.as_mut() {
            for _ in 0..all_placed.len() {
                progress(ProgressTick::Logic(
                    LogicStage::EntitySpawned,
                    bar.spawned(),
                ));
            }
            progress(ProgressTick::Logic(LogicStage::InitEntities, 0.91));
            progress(ProgressTick::Logic(LogicStage::Done, 1.0));
        }
        // Реестр ПРОХОДА — каждое посаженное тело записью, нагрузка = его номер в `all_placed`
        // (`spawn_runtime::Population::registry`). Перенумеровывается в реестр УРОВНЯ ниже, тем же
        // выражением, что и ключи товара.
        let pass_entities: registry::Registry<usize> = this_phase.registry;
        SpawnPass {
            all_placed,
            trader_stock_all,
            pass_entities,
        }
    }
}

/// Тела итогового списка: приехавшие первыми, «свои» строки таблицы выброшены, ключи товара и перенумерация пересчитаны.
fn seat_bodies_in_final_order(
    incoming: Option<&Incoming>,
    landed: Vec<PlacedCharacter>,
    all_placed: Vec<PlacedCharacter>,
    mut trader_stock_all: BTreeMap<usize, Vec<carried::Carried>>,
    suppressed: &mut BTreeMap<(String, usize), u32>,
    spawned: usize,
) -> SeatedBodies {
    if incoming.is_some() {
        // ⚠️ Условие — `incoming.is_some()`, а НЕ `landed.is_empty()`: приехать может и пустой отряд (переезд с карты, где он не сформировался), а фильтр строк «свой» ниже обязан отработать всё равно, иначе тела команды игрока из таблицы этой карты нарисуются вторыми экземплярами.
        // Приехавшие тела идут ПЕРВЫМИ (обоснование — в блоке `{ДИЗ}` выше, у самой посадки), поэтому пересчёт ключей `trader_stock_all` обязателен: номера тел населения сдвигаются на длину отряда, и без пересчёта товар уехал бы не тому торговцу.
        // Приезжий отряд торговцем не бывает, поэтому индекс торговца двигают только префикс отряда и ФИЛЬТР ниже; собирается руками (не `.filter().collect()`), чтобы НОВЫЙ индекс каждого оставленного тела был известен сразу, — иначе `trader_stock_all` не перекласть без второго хрупкого прохода «угадай, чьим был склад». `bodies.len()` уже считает префикс отряда, так что сдвиг выходит из того же выражения.
        let mut bodies: Vec<PlacedCharacter> = landed;
        bodies.reserve(all_placed.len());
        let mut stock_by_body: BTreeMap<usize, Vec<carried::Carried>> = BTreeMap::new();
        let mut renumbered: Vec<Option<usize>> = Vec::with_capacity(all_placed.len());
        for (old_index, body) in all_placed.into_iter().enumerate() {
            // Строки «своих» из таблицы уровня выбрасываются: эти тела уже приехали, второй экземпляр рисовать нельзя.
            if Squad::is_member(&body) {
                renumbered.push(None);
                continue;
            }
            // {РЕШ YOLO} Машина этой строки уехала с отрядом или брошена (тогда она уже в хвосте списка с `old_index >= spawned`).
            if old_index < spawned
                && body.section == Section::Vehicles
                && take_suppressed(suppressed, &body.person, body.record)
            {
                renumbered.push(None);
                continue;
            }
            if let Some(stock) = trader_stock_all.remove(&old_index) {
                stock_by_body.insert(bodies.len(), stock);
            }
            renumbered.push(Some(bodies.len()));
            bodies.push(body);
        }
        // «Приехавший боец никогда не торговец» подпёрто проверкой: у тела, выброшенного фильтром выше, товар исчезал бы молча.
        debug_assert!(
            trader_stock_all.is_empty(),
            "товар остался у тела, выброшенного фильтром: {:?}",
            trader_stock_all.keys().collect::<Vec<_>>()
        );
        (bodies, stock_by_body, renumbered)
    } else {
        // Ничего не выброшено и не добавлено в голову списка: номера прохода расстановки и есть номера итогового списка.
        let renumbered = (0..all_placed.len()).map(Some).collect();
        (all_placed, trader_stock_all, renumbered)
    }
}

/// Снять одну единицу подавления строки `(person, record)`; `true` — тело этой строки ставить не надо.
fn take_suppressed(
    suppressed: &mut BTreeMap<(String, usize), u32>,
    person: &str,
    record: usize,
) -> bool {
    match suppressed.get_mut(&(person.to_owned(), record)) {
        Some(count) if *count > 0 => {
            *count -= 1;
            true
        }
        _ => false,
    }
}

/// {РЕШ YOLO «Сохранять машину»} Машины, брошенные на этой карте ([`crate::logic::vehicle_memory`]): посадочная строка, номер в памяти и остаток здоровья. Клетка — запомненная, а если её заняли, ближайшая со свободным следом; места нет — машина не появляется (пишется в диагностику) и забывается.
fn seat_parked_cars(
    level_name: &str,
    grid: &Grid,
    people: &PeopleTables,
    occupied: &mut Occupancy,
    diagnostics: &mut BTreeSet<String>,
) -> Vec<(PlacedCharacter, u32, Option<i32>)> {
    let parked = crate::logic::vehicle_memory::with(|memory| memory.parked_on(level_name));
    let mut seated = Vec::new();
    for (id, car, at) in parked {
        let Some(tech) = people.tech.get(&car.person) else {
            diagnostics.insert(format!(
                "vehicles: брошенной машины {} нет в tech.txt -- забыта",
                car.person
            ));
            crate::logic::vehicle_memory::with(|memory| memory.forget(id));
            continue;
        };
        let rings = tech.size.occupied_rings();
        let Some(hex) = squad::seat_vehicle_near(grid, at.hex, rings, occupied) else {
            diagnostics.insert(format!(
                "vehicles: на `{}` нет места под след брошенной машины {} -- забыта",
                grid.level, car.person
            ));
            crate::logic::vehicle_memory::with(|memory| memory.forget(id));
            continue;
        };
        let record = crate::logic::vehicle_memory::with(|memory| memory.record_on(id, level_name));
        seated.push((
            PlacedCharacter {
                person: car.person.clone(),
                section: Section::Vehicles,
                hex,
                position: grid.hexes[hex].center,
                facing_degrees: at.facing_degrees,
                team: "none".to_owned(),
                label: String::new(),
                zone: String::new(),
                record,
                items: Vec::new(),
            },
            id,
            at.health,
        ));
    }
    seated
}

/// Общий список сущностей уровня: отряд регистрируется первым, население — в порядке итогового списка.
fn register_level_entities(
    pass_entities: &registry::Registry<usize>,
    renumbered: &[Option<usize>],
    placed_bodies: &[PlacedCharacter],
    entities: &mut registry::Registry<usize>,
) {
    // ОБЩИЙ СПИСОК СУЩНОСТЕЙ уровня. `{ДИЗ 0x516550}` — статический массив на 256 слотов
    // (`0x70F648`), индекс слота ЕСТЬ номер сущности; тело попадает в него при создании
    // (`sub_516E90` — последний вызов каждой из трёх фабрик `EntityBuilder`), приехавший отряд уже
    // лежит в нём: заход `sub_5107C0` сносит чужие (`sub_50B960(0x700, 0xFFFFFFFB, 0x3B0000)`),
    // своих не пересоздаёт. Поэтому отряд регистрируется ПЕРВЫМ, население — после, в порядке
    // итогового списка; нагрузка записи — номер тела в `placed_bodies` (он же в `placements`).
    // Младший байт слова — СТОРОНА из колонки `team` (`spawn_runtime::team_byte_for`: три места
    // вызова слота 5 `EntityBuilder`, таблица парсера `sub_549160`); слово берётся из реестра
    // ПРОХОДА, дописывается одно — `0x04` вступающим в отряд на этой карте. `[ДИЗ
    // 0x5C6780..0x5C67D8]` `0x04` ставится в момент ВСТУПЛЕНИЯ, не при создании и не по тому,
    // откуда игрок пришёл:
    // ```text
    // 0x5c678d  cmp esi, 4                 ; вступают в отряд игрока?
    // 0x5c6792  push 0x3b0000 / push esi / push 0x100
    // 0x5c67a1  call 0x516550 / 0x5c67a8 call 0x5205f0   ; begin(0x100, 4, 0x3B0000)
    // 0x5c67bd  cmp ecx,[eax+0xc] / 0x5c67c8 cmp ecx,[eax+0x10] ; отряд ещё пуст?
    // 0x5c67d8  call 0x5287f0              ; ВОТ ЗДЕСЬ телу переписывается младший байт
    // ```
    // а `sub_5287F0` кончается `{ДИЗ 0x528A3C..0x528A50}`:
    // ```text
    // 0x528a3e  call 0x516670   ; старый младший байт
    // 0x528a46  call 0x515a30   ; слово &= ~старый байт  -- младший байт обнулён
    // 0x528a50  call 0x518f80   ; слово |= новый байт
    // ```
    // Тело СОЗДАЁТСЯ со словом `вид | 0x10001` и получает `0x04` отдельным вызовом; у порта
    // вступление на своей карте — [`Squad::form`], фильтр (`section == People && team == "player"`)
    // повторён дословно. `{ДАН}` Подтверждение: заход `sub_5107C0` зовёт `sub_50B960(0x700,
    // 0xFFFFFFFB, 0x3B0000)` — сносит всех с битом в младшем байте, кроме `0x04`; со стартовым
    // умолчанием `0x01` снос вынес бы отряд при первом переходе. Регистрация отряда поднята выше
    // (реестр нужен конструктору `DoNotSpawnTeammateRule`); слова вида берутся из реестра ПРОХОДА,
    // не из секции, младший байт дописывается ровно вступившим.
    for (_, entry) in
        pass_entities.walk(registry::ANY_KIND, registry::ANY_TEAM, registry::ANY_PLACE)
    {
        let Some(index) = renumbered
            .get(*entry.payload())
            .copied()
            .expect("нагрузка записи прохода вне его собственного списка тел")
        else {
            // Тело выброшено фильтром «свой»: в итоговом списке его нет, значит нет места и в реестре.
            continue;
        };
        // На карте с приехавшим отрядом сюда не доходит ни одно «своё» тело (фильтр выше), так что ветка `0x04` работает ровно на стартовой карте.
        let body = &placed_bodies[index];
        let word = if body.section == Section::People && Squad::is_member(body) {
            entry.word().with_team(registry::TEAM_PLAYER_SQUAD)
        } else {
            entry.word()
        };
        entities.add(word, index);
    }
    debug_assert_eq!(
        entities.occupied(),
        placed_bodies.len(),
        "в реестре уровня не столько записей, сколько тел"
    );
}

/// Места тел для сцены: `hex`/`team`/`section` и всё, что нужно после закрытия таблиц.
fn build_placements(
    placed_bodies: &[PlacedCharacter],
    tables: &PopulationTables,
) -> Vec<PopulationPlacement> {
    // `hex`/`team`/`section` каждого тела снимаются здесь, ДО цикла, потребляющего `placed_bodies`: тело с неразрешившимися skin/species/clip всё равно занимает гекс
    // и годится в кандидаты `GameScene::squad_anchor_hex`, хотя не станет рисуемым [`PlacedCharacterInstance`] (у того нет ни `hex`, ни `team`).
    placed_bodies
        .iter()
        .map(|body| build_placement(body, tables))
        .collect()
}

/// Место одного тела, снятое с его строк таблиц людей и техники, инвентаря и ИИ, плюс запись героя ([`crate::logic::hero_records`]).
/// ≙ ветка `sub_57C2B0(имя) != 0` спавнера `sub_54C000`: герой, чьё прежнее тело ушло из реестра, получает в ПУСТЫЕ группы свои предметы, недостающие импланты, прокачку, опыт и полное здоровье.
/// Порядок оригинала: колонки спавна → предметы записи → очки хода по итоговому снаряжению (`sub_51FCC0(A, sub_5165F0(B))` после вставки), поэтому вес и стартовые очки хода считаются по восстановленному телу.
fn build_placement(body: &PlacedCharacter, tables: &PopulationTables) -> PopulationPlacement {
    let role = tables
        .people
        .people
        .get(&body.person)
        .map(|person| person.role);
    let record = crate::logic::hero_records::keeps_record(body.section, role)
        .then(|| crate::logic::hero_records::lookup(&body.person))
        .flatten();
    let Some(record) = record else {
        return build_fresh_placement(body, tables, None);
    };
    let mut inventory = carried::carry(&loadout::equip(
        &tables.item_sets,
        &tables.item_tables,
        body,
    ));
    let placed = record.restore_inventory(&mut inventory);
    // Колонки предметов тела переписываются по итоговому снаряжению: из них считаются вес, очки хода и скафандр.
    let mut restored = body.clone();
    restored.items = crate::logic::death::GROUPS
        .iter()
        .map(|&(group, column)| {
            let names = inventory
                .iter_group(group)
                .filter_map(|(_, item)| item.sys_name().map(str::to_owned))
                .collect();
            (column, names)
        })
        .collect();
    let mut placement = build_fresh_placement(&restored, tables, Some(inventory));
    record.restore_stats(&mut placement);
    eprintln!(
        "kdrport hero record: {} -- restored {placed} item(s), level {:?}",
        body.person,
        placement.experience.map(|experience| experience.level)
    );
    placement
}

/// Свежее место тела по строкам таблиц; `inventory` — уже собранный склад (запись героя), иначе колонки спавна.
fn build_fresh_placement(
    body: &PlacedCharacter,
    tables: &PopulationTables,
    inventory: Option<crate::logic::death::Inventory<carried::Carried>>,
) -> PopulationPlacement {
    let PopulationTables {
        people,
        unit_inv,
        item_tables,
        item_sets,
        locale2,
        level_thresholds,
        ai_table,
        ..
    } = tables;
    // Строки тела в обеих таблицах: у человека есть только первая, у техники только вторая, у торговца ни одной.
    let person_row = people.people.get(&body.person);
    let tech_row = people.tech.get(&body.person);
    // `None`, когда `unit_inv.txt` не загрузился или `body.person` — имя из `tech.txt`/торговца, а не `people.txt` (`character_movement`, `PopulationPlacement::movement`).
    // Тело из `tech.txt` получает свой снимок: очки хода прямо из колонки `movepoints` и цена гекса `VehicleMoveStrategy`; путь людей техника обслужить не может.
    let movement = movepoints::vehicle_movement(&body.person, people).or_else(|| {
        unit_inv.as_ref().and_then(|inv| {
            movepoints::character_movement(
                body,
                people,
                item_tables,
                item_sets,
                inv,
                // Живого состояния стойки/походки за ход пока нет — родной дефолт покоя (`PopulationPlacement::movement`).
                movepoints::Stance::SimpleStand,
                movepoints::Gait::Walk,
                // TODO: бонус силы от имплантов/черт не смоделирован (`movepoints::turn_start_mp`: остаётся видимым `0` в точке вызова).
                0,
            )
        })
    });
    // Разрешается ЗДЕСЬ, до литерала структуры: нужно двум полям (`inventory` берёт целиком, `resistances` читает надетое). Таблицы (`item_sets`, `item_tables`) функцию не переживают.
    let inventory =
        inventory.unwrap_or_else(|| carried::carry(&loadout::equip(item_sets, item_tables, body)));
    // Второе слагаемое каждого сопротивления: три геттера складывают два поля (`sub_5166E0`
    // шок, `sub_516480` пламя, `sub_516410` электро — `crate::logic::implants`). ⚠️ ПСК:
    // какие карманы вносят вклад — чтение порта (писатель поля бонусов не найден):
    // `Group::Implants` (колонка `implants`; `anna` на `club_out` несёт `(+ auto_medikit
    // antishocker antishocker antishocker brain_accelarator)`, `oilrill` на `science` три
    // `thermoregulator`) и `Group::Body` (`item_sets.txt` может вложить `implant(...)` в
    // `body`); голова, колени, рюкзак НЕ читаются; `Bonuses::from_worn` отбрасывает всё с
    // `status` не `always`.
    let worn = implants::Bonuses::from_worn(
        inventory
            .iter_group(crate::logic::death::Group::Body)
            .chain(inventory.iter_group(crate::logic::death::Group::Implants))
            .filter_map(|(_slot, item)| item.equipment(item_tables)),
    );
    PopulationPlacement {
        hex: body.hex,
        // `view_bone` из `people.txt`: `PeopleTables` функцию не переживает, а камера «из глаз» нуждается в имени каждый кадр. Пустое имя у `tech.txt` (`TechInfo::view_bone` — `Option`) = «нет кости, остаться на свободной камере»:
        // `sub_4B7C10` отказывает, когда `sub_444E70(mesh, name)` ничего не находит.
        view_bone: person_row
            .map(|person| person.view_bone.clone())
            .or_else(|| tech_row.and_then(|tech| tech.view_bone.clone()))
            .unwrap_or_default(),
        // Кости прицеливания — с той же строки, что `view_bone`; дуло машины — первая кость её строки `vehicle.txt` (`PeopleTables::vehicle_of`: соединение по `skin`).
        shot_bones: person_row
            .map(|person| person.shot_bones.clone())
            .or_else(|| tech_row.map(|tech| tech.shot_bones.clone()))
            .unwrap_or_default(),
        muzzle_bone: tech_row
            .and_then(|tech| people.vehicle_of(tech))
            .map(|vehicle| vehicle.bone_one.clone())
            .unwrap_or_default(),
        is_vehicle: people.tech.contains_key(&body.person),
        tech_weapon: tech_row
            .filter(|tech| tech.is_armed())
            .map(TechInfo::as_weapon),
        // Читается с той же строки `tech.txt`, что `tech_weapon`: `as_weapon` его роняет (`PopulationPlacement::tech_hit_effect`). Не фильтруется `is_armed`: ячейка безоружной строки пуста (замер: все 47).
        tech_hit_effect: tech_row.map_or_else(String::new, |tech| tech.hit_effect.clone()),
        tech_trace_effect: tech_row.map_or_else(String::new, |tech| tech.trace_effect.clone()),
        // Три колонки смерти техники с той же строки `tech.txt`, что `tech_hit_effect` (§5.3/§5.4): таблицы закрываются.
        tech_death_effect: tech_row.map_or_else(String::new, |tech| tech.death_effect.clone()),
        tech_death_damage: tech_row.map_or_else(TechDamage::default, |tech| tech.death_damage),
        tech_death_radius: tech_row.map_or(0.0, |tech| tech.death_radius),
        // Колонка `size` из `tech.txt`, переведённая через собственные несортированные коды размера движка (`PopulationPlacement::footprint_rings`). Человека в `people.tech` нет — остаётся `0`, как у оригинала.
        footprint_rings: tech_row.map_or(0, |tech| tech.size.occupied_rings()),
        // Где тело НАЧАЛО: `hex` двигается при ходьбе, а `CircleCheckPoints` гражданского рисуется вокруг клетки расстановки (`sub_5221F0` снимает позицию при построении один раз).
        spawn_hex: body.hex,
        spawn_facing_degrees: body.facing_degrees,
        team: body.team.clone(),
        section: body.section,
        position: body.position,
        facing_degrees: body.facing_degrees,
        sys_name: body.person.clone(),
        record: body.record,
        // Столбцы `label`/`zone` той же строки расстановки — снимок при загрузке (`PopulationPlacement::label`).
        label: body.label.clone(),
        spawn_zone: body.zone.clone(),
        // Читается здесь, из ещё открытых таблиц: гейт использования нужен после их закрытия (`PopulationPlacement::wisdom`).
        wisdom: person_row.map_or(0, |person| person.wisdom),
        // Второе слагаемое `sub_516C50` — из тех же `worn`-бонусов, что и сопротивления ниже (`PopulationPlacement::wisdom_bonus`).
        wisdom_bonus: worn.wisdom,
        // Остальные каналы `A` оригинала — тот же одноразовый пересчёт при построении тела. СТАРТОВОЕ заполнение живых каналов: писатель установки (`sub_516F50` / `sub_516CD0`, [`GameScene::click_inventory_slot`]) добавляет дельты, повторного чтения инвентаря поверх живых каналов нет.
        accuracy_bonus: worn.accuracy,
        // Долг точности за бег (`H[68]`) при построении всегда пуст: оригинал строит человека с нулевыми очередями восстановления.
        run_accuracy_debt: 0,
        strength_bonus: worn.strength,
        reaction_bonus: worn.reaction,
        regeneration: worn.health,
        sight_bonus: worn.sight as f32,
        // Свежее тело без применённой прокачки: блоки A и B совпадают, восемь сумм [`Self::levelup`] пусты.
        levelup: [0; crate::logic::levelup::TRAIT_COUNT],
        // Колонка `rank` из `people.txt` — читается с выбранного тела: сущности `"player"` у порта нет (`PopulationPlacement::rank`).
        rank: person_row.map_or(0, |person| person.rank),
        // Вес «опасности» боевой темы (`danger_points`): человек и техника читают свою колонку, торговцу (нет ни в people, ни в tech) — 0.
        danger_points: if let Some(person) = person_row {
            person.danger_points
        } else {
            tech_row.map_or(0, |tech| tech.danger_points)
        },
        // Колонка `type`: снимок, потому что таблицы закрываются, а `recompute_alert_stances` спрашивает роль на каждом пересчёте.
        role: person_row.map(|person| person.role),
        // См. `PopulationPlacement::cannot_dismiss`. Тело не из `people.txt` (техника, торговец) остаётся `false` («выгнать можно»), в отряд всё равно не вступает.
        cannot_dismiss: person_row.is_some_and(|person| person.cannot_dismiss),
        // Три колонки `tech.txt`, которые читает взлом. Человека в `people.tech` нет — `false`/`0`/`0`, как нашли бы геттеры оригинала.
        is_robot: tech_row.is_some_and(|tech| hack::is_robot(tech.kind)),
        // Та же колонка, второе её значение — `sub_517340`.
        is_tech: tech_row.is_some_and(|tech| hack::is_tech(tech.kind)),
        intelligence: tech_row.map_or(0, |tech| tech.intelligence),
        experience_for_hack: tech_row.map_or(0, |tech| tech.experience_for_hack),
        // Две колонки носителя (`прототип+0x5C` и `прототип+0x60`), снятые по той же причине. Человек и торговец в `people.tech` не лежат — нули: посадить в них нельзя, вместимость обязана быть СТРОГО больше экипажа.
        carrier_capacity: tech_row.map_or(0, |tech| tech.capacity),
        driver_skill_required: tech_row.map_or(0, |tech| tech.drive),
        // Живой баланс начинает ход полным (`PopulationPlacement::current_mp`); `None` ровно у тел, у которых `movement` — `None`.
        current_mp: movement.as_ref().map(|movement| movement.turn_start_mp),
        // Поля шагов начала хода: `mp_correction` пишет шок (`take_shock`, `sub_514350`), `periodic_damage` писателя не имеет (UNRESOLVED) — оба 0 при загрузке.
        mp_correction: 0,
        stun: Default::default(),
        implant_shock: false,
        implant_fades: Vec::new(),
        periodic_damage: 0,
        movement,
        // Заполняется ниже, когда для тела разрешён `class` (запись `placements[placement_index].walk_speed = ...`). Тело, не дошедшее до неё (техника, торговец, провал skin/species), остаётся без замеренных скоростей,
        // ячеек `Run` и с `can_run = false` — верный ответ для тела без системы походок.
        walk_speed: None,
        run_speed: None,
        crouch_walk_speed: None,
        crouch_run_speed: None,
        run_clips_by_stance: [0, 0],
        gait: movepoints::Gait::Walk,
        // Как ведёт себя свежий `GraphHuman`: walk / stand / Simple (`movepoints::Stance`: `sub_545720` пишет 0/0/2, читатели проверяют `== 1`).
        stance: movepoints::Stance::SimpleStand,
        // Подрежим свежего `GraphHuman` — литеральная `2` из `sub_545720`, «никого не вижу». Настоящее значение придёт последним шагом загрузки, из `GameScene::recompute_alert_stances`.
        alert: false,
        // Читается здесь, из открытых таблиц: `can_crouch`/`can_run` нужны после их закрытия (`PopulationPlacement::wears_scuba`). Техника/торговец брони, которую порт моделирует, не носят.
        wears_scuba: movepoints::wears_scuba(body, item_tables, item_sets),
        // Семь колонок спавна становятся живым инвентарём по слотам здесь и больше нигде — последнее место, где существует `PlacedCharacter::items`.
        inventory,
        // Объект хранилища оригинала обнулён: `+72` = `0` (источник предметов — руки), курсора у стратегии ещё нет.
        fast_access: false,
        fast_access_slot: None,
        fast_access_item: None,
        // Заполняется ниже, в том же цикле людей, что разрешает вид тела: списка видов здесь ещё нет. Тело, не дошедшее до записи (техника, торговец, провал skin), остаётся без пропа — его оно и рисует.
        drawn_prop_kind: None,
        drawn_body_kind: None,
        said_weapon_voices: 0,
        // `label` → `ai.txt` → `subteam` — ЕДИНСТВЕННЫЙ писатель имени подкоманды ≙ `[ПСК
        // 0x5526E0:130..143, ДИЗ 0x5527D4/0x5527DC]`: контекст создаётся из колонки
        // `subteam` `Scripts/Spawn/ai.txt`, `none` и пустая строка контекста НЕ создают,
        // ворот по стороне нет (ветка «стороне игрока — `"player"`» — изобретение порта;
        // ключ стороны `4` во враждебности — литерал `"player"` со стека `sub_5767A0`).
        // {ДАН} у восьми строк `team=player` (`h_house`, `cybercenter` ×3, `prison` ×3,
        // `h_sandbox`) label `some_label` → `ai.txt none`.
        subteam: ai_table
            .get(&body.label)
            .map(|row| row.subteam.as_str())
            .filter(|subteam| *subteam != "none")
            .map_or(String::new(), str::to_owned),
        behaviour: ai_table
            .get(&body.label)
            .map_or(ai_table::Behaviour::None, |row| row.behaviour.clone()),
        morale: match body.section {
            Section::People => person_row.map(|person| person.morale),
            Section::Vehicles | Section::Traders => None,
        },
        panic: panic::PanicSelector::new(),
        // Оба пусты: до первого хода никто не обстрелян и ничего не сказано (нулевые поля узла).
        shot_at_from: None,
        reported_enemy_at: None,
        reported_enemy_reporter: None,
        // У гражданского нет точки маршрута, пока узел её не запросит; никто ещё не обстрелян.
        civilian_point: None,
        civilian_hit: None,
        accuracy: match body.section {
            Section::People => person_row.map(|person| person.accuracy as f32),
            Section::Vehicles | Section::Traders => None,
        },
        // Записанные базы для пересчёта ран (`sub_526BE0` читает запись, не канал) — снимок тем же местом, что сами каналы.
        record_accuracy: person_row.map_or(0, |person| person.accuracy),
        record_dexterity: person_row.map_or(0, |person| person.dexterity),
        // Две метательные характеристики с той же строки и тем же матчем секции (`PopulationPlacement::strength`: что оригинал прибавляет к силе, чего порт не может).
        strength: match body.section {
            Section::People => person_row.map(|person| person.strength),
            Section::Vehicles | Section::Traders => None,
        },
        dexterity: match body.section {
            Section::People => person_row.map(|person| person.dexterity),
            Section::Vehicles | Section::Traders => None,
        },
        reaction: match body.section {
            Section::People => person_row.map(|person| person.reaction),
            Section::Vehicles | Section::Traders => None,
        },
        mechanics: match body.section {
            Section::People => person_row.map(|person| person.mechanics),
            Section::Vehicles | Section::Traders => None,
        },
        // База `people.txt` ПЛЮС бонус надетого: именно это возвращают все три геттера оригинала. Без зажима: у `damage::resisted` его тоже нет, итог выше `100` превращает удар в лечение,
        // и достичь этого могут только импланты (`implants`; `oilrill` даёт `10 + 3*45 = 145` пламени по строке `science.txt`).
        resistances: match body.section {
            Section::People => worn.resistances(
                person_row.map_or(0, |person| person.shock_res),
                person_row.map_or(0, |person| person.electric_res),
                person_row.map_or(0, |person| person.flame_res),
            ),
            // У техники/торговца в `tech.txt` колонок сопротивления нет (замер: заголовка `*_res` нет), надетого порт не моделирует: оба слагаемых нули, сумма `Resistances::default()`.
            Section::Vehicles | Section::Traders => damage::Resistances::default(),
        },
        can_run: false,
        weapon_class: None,
        // Наполняется циклом разовых тел ниже: колонка известна только там, где разрешаются пулы.
        animations: String::new(),
        // Читается с той же строки `people`/`tech`, что `movement`/`character_movement`; `Section::Traders` и неразрешённый `sys_name` дают `None`, как `crate::logic::vision::spectator_for`.
        sight: match body.section {
            Section::People => {
                person_row.map(|person| (person.sight_radius as f32, person.sight_angle as f32))
            }
            Section::Vehicles => {
                tech_row.map(|tech| (tech.sight_radius as f32, tech.sight_angle as f32))
            }
            Section::Traders => None,
        },
        // Тот же матч секции, что у `sight`, по колонке `health` (`PopulationPlacement::health`); свежее тело цело (`Health::full`).
        // Торговец получает [`TRADER_HEALTH`] (решение порта: величины в данных движка нет). Без пула все три пути урона молча отказывали торговцу (гейт `fire_between`, `apply_bullet_arrival`, фильтр жертв `detonate_grenade`): Ctrl-огонь не делал ничего.
        health: match body.section {
            Section::People => person_row.map(|person| health::Health::full(person.health)),
            Section::Vehicles => tech_row.map(|tech| health::Health::full(tech.health)),
            Section::Traders => Some(health::Health::full(TRADER_HEALTH)),
        },
        // Номер в памяти машин ставит посадка бойца или возвращение брошенной машины, не таблица.
        kept_car: None,
        // Опыт/уровень/очки/мораль — только людям; `Experience::at_spawn` повторяет `sub_511DF0` + `{ДИЗ 0x511EF3..0x511F07}` (базовые уровни `base_levelup`, нулевые очки, полная мораль).
        experience: match body.section {
            Section::People => person_row.map(|person| {
                crate::logic::experience::Experience::at_spawn(person, level_thresholds)
            }),
            Section::Vehicles | Section::Traders => None,
        },
        // Цена смерти — колонка `experience` человека либо `expirience_for_kill` техники (`sub_50F7F0` берёт слотом 5/7).
        exp_for_kill: match body.section {
            Section::People => person_row.map_or(0, |person| person.experience),
            Section::Vehicles => tech_row.map_or(0, |tech| tech.experience_for_kill),
            Section::Traders => 0,
        },
        // `fibre` и `levelup_rise` — только людям: штраф морали (`sub_5274C0`) и очки за уровень (`sub_527530`).
        fibre: person_row.map_or(0.0, |person| person.fibre),
        levelup_rise: person_row.map_or(0, |person| person.levelup_rise),
        // Пороги ИИ-позиции — колонки `ai_min_damage`/`ai_min_accuracy` строки человека (`sub_5B23E0(я)`); у не-людей строки нет — умолчания `sub_5193A0`.
        ai_min_damage: person_row.map_or(
            crate::logic::people::AI_MIN_DAMAGE_PERCENT_DEFAULT * 0.01_f32,
            |person| person.ai_min_damage,
        ),
        ai_min_accuracy: person_row
            .map_or(crate::logic::people::AI_MIN_ACCURACY_DEFAULT, |person| {
                person.ai_min_accuracy
            }),
        // Режим, с которого стартует каждое тело (`PopulationPlacement::fire_mode`: поле тела, не сцены).
        fire_mode: accuracy::FireMode::Aimed,
        // Свежее тело цело, `sub_526B50` и так сбрасывает пять слотов при полном здоровье: штраф нулевой по обоим путям.
        stat_penalties: crate::logic::treatment::StatPenalties::default(),
        // Ни одного шага сквозь огонь — счётчик `strategy[+88]` тела.
        fire_steps: 0,
        // Жив.
        corpse: None,
        // На уровне; `disappear(X)` — единственное, что это меняет.
        description: placement_description(people, locale2, body),
        display_name: placement_display_name(people, body),
    }
}

/// Биография тела: оверлей, не таблица.
fn placement_description(
    people: &PeopleTables,
    locale2: &crate::data::locale2::Locale2,
    body: &PlacedCharacter,
) -> String {
    // Оверлей, не таблица
    // (см. `locale2`): сначала `people`, затем `tech`; нет ключа — пустая биография
    // (`Locale2::field` без запасного значения). Третьим — торговцы, по тем же {ДИЗ},
    // что у `display_name` ниже: `sub_57D900` кладёт «traders.»+sys+«.description» в те
    // же +28 записи вида ({ДИЗ} 0x57dad1: `push 0x694404` («traders.»), `push 0x6905a4`
    // (».description") → `operator=` на `[esi+0x1c]`).
    let from_people = locale2.field("people", &body.person, "description");
    let from_people = if from_people.is_empty() {
        locale2.field("tech", &body.person, "description")
    } else {
        from_people
    };
    if from_people.is_empty() {
        people
            .traders
            .traders
            .get(&body.person)
            .map(|trader| trader.description.clone())
            .unwrap_or_default()
    } else {
        from_people.to_owned()
    }
}

/// Имя для строки реплики — из локализованных таблиц: `people`, `tech`, торговцы.
fn placement_display_name(people: &PeopleTables, body: &PlacedCharacter) -> String {
    // Имя для строки реплики — из локализованных таблиц: `people`, `tech`, торговцы. У
    // оригинала запись вида одна на все три вида тел (`EntityInfo`: +4 sys_name / +16
    // имя / +28 описание; `HumanInfo`/`TraderInfo` — наследники [RTTI]); каждый
    // загрузчик кладёт локализованное имя в +16: people `sub_5193A0` ({ДИЗ} 0x519625:
    // `call 0x5c31a0` → `lea ecx,[ebx+0x10]`), tech `sub_51A610`, traders `sub_57D900`
    // ({ДИЗ} 0x57da97). `sub_52B5B0` = `this+16`; реплика всегда «имя + ": " + текст»
    // ({ДИЗ} 0x550FFD…0x55102A, разделитель 0x692BCC), и для Traders. Без
    // traders-поиска имя пусто у samlee, toru, doshi, toshi, tom, mila, chris, mary,
    // rob (с people/tech не пересекаются).
    people
        .people
        .get(&body.person)
        .map(|person| person.name.clone())
        .or_else(|| people.tech.get(&body.person).map(|tech| tech.name.clone()))
        .or_else(|| {
            people
                .traders
                .traders
                .get(&body.person)
                .map(|trader| trader.name.clone())
        })
        .unwrap_or_default()
}

/// Поза (походка + стойка) приехавшего отряда и индексы его тел в списке мест.
fn arrived_squad_slots(
    incoming: Option<&Incoming>,
    squad: &Squad,
    placements: &[PopulationPlacement],
) -> (Vec<(movepoints::Gait, movepoints::Stance)>, Vec<usize>) {
    // Поза (походка + стойка) приехавшего отряда: тела порт СОБРАЛ ЗАНОВО, `+44`/`+48`
    // восстанавливаются (оригинал не конструирует: `UsualLevelEnter` `sub_5107C0` размещает
    // существующие). Порядок: стойка — ДО цикла резолва (от неё вето `sub_514A70`: клетка `Run`
    // ТЕКУЩЕЙ стойки, `run_clips_by_stance`, и блок клипов `Sit`/`SimpleStand` при
    // `characters.push`); походка — ПОСЛЕ (её вето читает `can_run` из цикла).
    let carried_poses: Vec<(movepoints::Gait, movepoints::Stance)> = match incoming {
        Some(_) => squad
            .members
            .iter()
            .map(|member| (member.gait, member.stance))
            .collect(),
        // Свежая загрузка: отряд ФОРМИРУЕТСЯ здесь, восстанавливать нечего; тела на дефолте конструктора (`sub_545720`: шаг / стоя).
        None => Vec::new(),
    };
    let squad_bodies: Vec<usize> = if carried_poses.is_empty() {
        Vec::new()
    } else {
        // Тот же фильтр, которым отряд отбирается на другом конце переезда (`GameScene::squad_body_indices`, `Squad::form`): при живом `incoming` строки `team == "player"` карты выброшены, это ровно приземлившиеся тела в порядке `Squad::members`.
        placements
            .iter()
            .enumerate()
            .filter(|(_, placement)| {
                placement.section == Section::People && placement.team == squad::PLAYER_TEAM
            })
            .map(|(index, _)| index)
            .collect()
    };
    (carried_poses, squad_bodies)
}

/// Тело приехавшего бойца — то же самое, не собранное заново: берётся живым из реестра, из новой сборки остаётся только место.
fn restore_arrived_placements(
    incoming: Option<&Incoming>,
    registry: &registry::Registry<Body>,
    squad_bodies: &[usize],
    placements: &mut [PopulationPlacement],
) {
    // Тело приехавшего бойца — ТО ЖЕ САМОЕ, не собранное заново: `{ДИЗ 0x5107C0}` `UsualLevelEnter`
    // сущностей не конструирует; заход сносит чужих (`sub_50B960(0x700, ~4, 0x3B0000)`,
    // `sub_50B960(~0x100, 0xFF, 0x3B0000)`), остальных ПЕРЕСТАВЛЯЕТ обходом `sub_5205F0(0x700,
    // 0xFF, 0x3B0000)` (слот 8 — точка входа, слот 11 — случайный угол); здоровье, рюкзак, опыт не
    // трогаются. Тело берётся ЖИВЫМ из реестра по [`SquadMember::body`] ([`super::entities`]); из
    // НОВОЙ сборки — место, строка таблицы, кэш рендера.
    let carried_from_registry: Vec<Option<PopulationPlacement>> = match incoming {
        Some(value) => value
            .squad
            .members
            .iter()
            .map(|member| {
                member
                    .body
                    // ⛔ Пустой номер в реестре (тело погибло на прошлой карте) — не ошибка: место собирается из таблицы этой карты.
                    .and_then(|slot| registry.payload(slot))
                    .map(|body| body.placement().clone())
            })
            .collect(),
        None => Vec::new(),
    };
    if incoming.is_some() {
        for (&index, carried) in squad_bodies.iter().zip(carried_from_registry.iter()) {
            let Some(carried) = carried.as_ref() else {
                continue;
            };
            let fresh = &mut placements[index];
            let (hex, spawn_hex, position, facing_degrees, record) = (
                fresh.hex,
                fresh.spawn_hex,
                fresh.position,
                fresh.facing_degrees,
                fresh.record,
            );
            *fresh = carried.clone();
            // Место даёт эта карта: клетку и угол выбрала `squad::land` тем же жребием, каким оригинал зовёт слоты 8 и 11.
            fresh.hex = hex;
            fresh.spawn_hex = spawn_hex;
            fresh.position = position;
            fresh.facing_degrees = facing_degrees;
            fresh.record = record;
            // Кэш «рендеру сказали, что в руке» — про прошлую карту, её моделей здесь нет.
            fresh.drawn_prop_kind = None;
            fresh.drawn_body_kind = None;
            // Память боя (в кого стреляли, куда бежать докладывать) — номера тел ПРОШЛОЙ карты.
            fresh.shot_at_from = None;
            fresh.reported_enemy_at = None;
            fresh.reported_enemy_reporter = None;
            fresh.civilian_point = None;
        }
    }
}

/// {РЕШ YOLO «Транспорт едет с отрядом»} Техника приезжает ТОЙ ЖЕ, не собранной заново: здоровье, патроны, сторона и прочее берутся живыми из старой записи, из новой сборки остаются место, клетка и угол (как у людей, [`restore_arrived_placements`]). `first` — индекс первой машины в списке мест, `slots` — старые номера слотов в порядке посадки.
fn restore_carried_vehicles(
    registry: &registry::Registry<Body>,
    level_name: &str,
    first: usize,
    slots: &[usize],
    placements: &mut [PopulationPlacement],
) {
    for (offset, &slot) in slots.iter().enumerate() {
        let Some(old) = registry.payload(slot).map(|body| body.placement().clone()) else {
            continue;
        };
        let fresh = &mut placements[first + offset];
        let (hex, spawn_hex, position, facing_degrees, record) = (
            fresh.hex,
            fresh.spawn_hex,
            fresh.position,
            fresh.facing_degrees,
            fresh.record,
        );
        *fresh = old;
        fresh.hex = hex;
        fresh.spawn_hex = spawn_hex;
        fresh.position = position;
        fresh.facing_degrees = facing_degrees;
        // {РЕШ YOLO} Строка расстановки — только дома: номер чужой карты обманул бы здешний счётчик убитых.
        fresh.record = match fresh.kept_car {
            Some(id) => {
                crate::logic::vehicle_memory::with(|memory| memory.record_on(id, level_name))
            }
            None => record,
        };
        fresh.drawn_prop_kind = None;
        fresh.drawn_body_kind = None;
        fresh.shot_at_from = None;
        fresh.reported_enemy_at = None;
        fresh.reported_enemy_reporter = None;
        fresh.civilian_point = None;
    }
}

/// Первая половина восстановления позы: стойка, ДО цикла разрешения видов.
fn restore_arrived_stances(
    squad_bodies: &[usize],
    carried_poses: &[(movepoints::Gait, movepoints::Stance)],
    placements: &mut [PopulationPlacement],
) {
    for (&index, &(_, stance)) in squad_bodies.iter().zip(carried_poses.iter()) {
        let entry = &mut placements[index];
        // `sub_514AF0` (скафандр): в скафандре не приседают. Тело приезжает стоя, как сделал бы оригинал, откажи он в приседе на этой карте.
        if stance.is_crouching() && !entry.can_crouch() {
            continue;
        }
        entry.stance = stance;
    }
}

/// Связка «член отряда → тело» переезжает без переприсвоения номеров.
fn squad_body_links(
    incoming: Option<&Incoming>,
    registry: &registry::Registry<Body>,
    squad_bodies: &[usize],
    placed_bodies: &[PlacedCharacter],
    squad_landed: usize,
) -> (BTreeMap<usize, usize>, Vec<Option<usize>>) {
    // Связка «член отряда → тело» переезжает БЕЗ переприсвоения (номер окончательный — посадка
    // [`seat_bodies`]): `preassigned` — номера, которые тело УЖЕ носит в реестре
    // ([`super::entities`]), `{ДИЗ 0x5107C0}` слоты 8/11 записи не пересоздают;
    // `squad_member_bodies` — ИНДЕКС прохода на члена в порядке `members` (у приехавшего
    // `0..squad_landed`; у отряда карты — строки `team == "player"` в порядке [`Squad::form`]), по
    // нему конструктор пишет [`SquadMember::body`].
    let preassigned: BTreeMap<usize, usize> = match incoming {
        Some(value) => squad_bodies
            .iter()
            .zip(value.squad.members.iter())
            .filter_map(|(&index, member)| {
                member
                    .body
                    // ⛔ Пустой слот (тело погибло) — «собрать заново», не ошибка.
                    .filter(|&slot| registry.is_occupied(slot))
                    .map(|slot| (index, slot))
            })
            .collect(),
        None => BTreeMap::new(),
    };
    let squad_member_bodies: Vec<Option<usize>> = match incoming {
        // Приехавший отряд: член `i` — тело `landed[i]`, проход `i`; членам без клеток (`landed` короче) тела нет.
        Some(_) => (0..squad_landed).map(Some).collect(),
        // Свой отряд: [`Squad::form`] берёт строки `team == "player"` слева направо — те же индексы, что легли в реестр прохода.
        None => placed_bodies
            .iter()
            .enumerate()
            .filter(|(_, body)| body.section == Section::People && Squad::is_member(body))
            .map(|(index, _)| Some(index))
            .collect(),
    };
    (preassigned, squad_member_bodies)
}

/// Таблица торговцев нужна, только если в списке есть хоть одно тело секции `traders`.
fn load_trader_table(
    assets: &Assets,
    placed_bodies: &[PlacedCharacter],
    diagnostics: &mut BTreeSet<String>,
) -> Option<crate::logic::trade::TraderTable> {
    // Таблица торговцев нужна здесь: торговец тоже рисуется. Читается только при наличии хоть одной строки секции `traders`.
    if placed_bodies
        .iter()
        .any(|placed| placed.section == Section::Traders)
    {
        match crate::logic::trade::TraderTable::load(assets) {
            Ok(table) => Some(table),
            Err(error) => {
                diagnostics.insert(format!("population: traders.txt: {error}"));
                None
            }
        }
    } else {
        None
    }
}

/// Накопитель цикла разрешения видов: списки видов и персонажей, кеши клипов и счётчики пропусков.
struct BodyDrawing<'a> {
    assets: &'a Assets,
    tables: &'a PopulationTables,
    anispeed: f32,
    kinds: Vec<CharacterKindInput>,
    /// Номер первого вида, который заведёт этот проход: виды уровня уже лежат в [`crate::level::gpu::PreparedLevel::character_kinds`], новые встают за ними. `0` при загрузке.
    kind_base: usize,
    /// Ключ `.SKIN` → номер вида в общей нумерации уровня. Скриптовый проход начинает с видов, уже известных уровню ([`ScriptedSpawn::kind_keys`]), и знакомую модель не разбирает второй раз.
    kind_cache: BTreeMap<String, usize>,
    /// ПРОП-половина `kind_cache`: только модели, которые называет предмет, чтобы [`GameScene::prop_kind_of`] не ответил скином ТЕЛА с тем же путём.
    prop_kinds: BTreeMap<String, usize>,
    person_skin_kinds: BTreeMap<String, [Option<usize>; 6]>,
    clip_caches: ClipCaches,
    /// Параллельно местам; `None` у тел без разрешённого вида (техника, торговец, провал скина).
    stance_pools: Vec<Option<BodyPools>>,
    characters: Vec<PlacedCharacterInstance>,
    /// ⛔ `placements[i]` и `characters[i]` — НЕ одно тело: торговцы и сбои резолва пропускают `characters.push`, нумерации расходятся с первого пропуска (`PopulationAssembly::drawn`).
    drawn: Vec<Option<usize>>,
    tech_skipped: usize,
    trader_skipped: usize,
    people_skipped: usize,
    /// В какую колонку матрицы видов попало каждое тело — для сводки загрузки.
    class_counts: BTreeMap<WeaponClass, usize>,
    tech_drawn: usize,
}

impl<'a> BodyDrawing<'a> {
    fn new(assets: &'a Assets, tables: &'a PopulationTables, anispeed: f32, bodies: usize) -> Self {
        Self {
            assets,
            tables,
            anispeed,
            kinds: Vec::new(),
            kind_base: 0,
            kind_cache: BTreeMap::new(),
            prop_kinds: BTreeMap::new(),
            person_skin_kinds: BTreeMap::new(),
            clip_caches: ClipCaches {
                pools: BTreeMap::new(),
                clips: BTreeMap::new(),
                species: BTreeMap::new(),
            },
            stance_pools: (0..bodies).map(|_| None).collect(),
            characters: Vec::new(),
            drawn: vec![None; bodies],
            tech_skipped: 0,
            trader_skipped: 0,
            people_skipped: 0,
            class_counts: BTreeMap::new(),
            tech_drawn: 0,
        }
    }

    /// Разрешает вид одного тела и, если всё сошлось, дописывает персонажа; тело, не дошедшее до рисования, пропускается с диагностикой.
    fn draw_body(
        &mut self,
        placement_index: usize,
        placed: &PlacedCharacter,
        placements: &mut [PopulationPlacement],
        trader_table: Option<&crate::logic::trade::TraderTable>,
        rng: &mut Lehmer,
        diagnostics: &mut BTreeSet<String>,
    ) {
        let assets = self.assets;
        let units_shader = &self.tables.units_shader;
        match placed.section {
            Section::Vehicles => {
                self.draw_vehicle(placement_index, placed, placements, rng, diagnostics);
                return;
            }
            // Торговец рисуется тем же путём, что и человек: {ДАН} `Scripts/Logic/traders.txt` несёт `skin` и `animations` на каждую из пятнадцати колонок.
            Section::Traders | Section::People => {}
        }
        let Some((body_skin, body_animations)) = self.body_skin_and_animations(
            placement_index,
            placed,
            placements,
            trader_table,
            diagnostics,
        ) else {
            return;
        };
        let Some(kind) = resolve_character_kind(
            assets,
            units_shader,
            &skin_logical_path(&body_skin),
            &mut self.kinds,
            self.kind_base,
            &mut self.kind_cache,
            diagnostics,
        ) else {
            if placed.section == Section::Traders {
                self.trader_skipped += 1;
            } else {
                self.people_skipped += 1;
            }
            return;
        };
        let (held_item, class) = self.resolve_held_item(placement_index, placements, diagnostics);
        let held_kind =
            self.resolve_prop_kinds(placement_index, placements, &held_item, diagnostics);
        let Some(idle_pools) = resolve_idle_pools(
            assets,
            &body_animations,
            class,
            &mut self.clip_caches,
            diagnostics,
        ) else {
            if placed.section == Section::Traders {
                self.trader_skipped += 1;
            } else {
                self.people_skipped += 1;
            }
            return;
        };
        self.record_gait_speeds(
            placement_index,
            placed,
            placements,
            &idle_pools,
            &body_animations,
            class,
            diagnostics,
        );
        self.push_character(
            placement_index,
            placed,
            placements,
            idle_pools,
            kind,
            held_kind,
            rng,
        );
    }

    /// Машина: полная скиновая модель с теми же семью действиями, что у человека, но джойн через `species/vehicle.txt`.
    fn draw_vehicle(
        &mut self,
        placement_index: usize,
        placed: &PlacedCharacter,
        placements: &mut [PopulationPlacement],
        rng: &mut Lehmer,
        diagnostics: &mut BTreeSet<String>,
    ) {
        let assets = self.assets;
        let people = &self.tables.people;
        let units_shader = &self.tables.units_shader;
        let anispeed = self.anispeed;
        // Скорость ходьбы техники возвращается отсюда, замеренная по её `Walk` ([`resolve_vehicle_idle_pools`]).
        let mut vehicle_walk_speed = None;
        // Слот, в который ляжет тело при успехе: `resolve_vehicle_body` делает РОВНО один `characters.push`, только на пути `true`.
        let drawn_slot = self.characters.len();
        if resolve_vehicle_body(
            assets,
            units_shader,
            people,
            placed,
            &mut self.kinds,
            self.kind_base,
            &mut self.kind_cache,
            &mut self.clip_caches,
            rng,
            &mut self.characters,
            &mut vehicle_walk_speed,
            anispeed,
            diagnostics,
        ) {
            self.tech_drawn += 1;
            if let Some(slot) = self.drawn.get_mut(placement_index) {
                *slot = Some(drawn_slot);
            }
            if let Some(entry) = placements.get_mut(placement_index) {
                entry.walk_speed = vehicle_walk_speed;
            }
        } else {
            self.tech_skipped += 1;
        }
    }

    /// Откуда модель и виды движений: секция решает ТАБЛИЦУ, дальше путь один; `None` — тело пропущено.
    fn body_skin_and_animations(
        &mut self,
        placement_index: usize,
        placed: &PlacedCharacter,
        placements: &[PopulationPlacement],
        trader_table: Option<&crate::logic::trade::TraderTable>,
        diagnostics: &mut BTreeSet<String>,
    ) -> Option<(String, String)> {
        let people = &self.tables.people;
        let item_tables = &self.tables.item_tables;
        Some(match placed.section {
            Section::People => {
                let Some(person) = people.people.get(&placed.person) else {
                    // Защитно: `populate` уже проверил имя по `people.people`, на реальных данных недостижимо; диагностируемый пропуск вместо panic/`.expect` (данные без паник).
                    self.people_skipped += 1;
                    diagnostics.insert(format!(
                        "population: record {}: {:?} vanished from people.txt after placement",
                        placed.record, placed.person
                    ));
                    return None;
                };
                // Скин тела по надетой броне — `{ДИЗ sub_548020}` бит 2 (+0x1C): `sub_520630(&it, 2, 0x10)` = первый предмет ГРУППЫ 2 (Body) класса 16; нет брони → код 1 (`norm`, базовый `skin`),
                // есть → `sub_4714C0(info)` = колонка `suit` брони (`ArmorInfo+0x64`, коды `sub_535750`: norm/suit1..4/scuba). Код → одна из шести строк `HumanInfo` (`sub_5193A0`: skin, Suit1..4, Scuba; порт — `SuitCode::body_skin`).
                // Оригинал пересчитывает при каждой смене брони (`sub_5479D0` → `sub_449430`): порт делает это в рантайме ([`GameScene::take_body_kind_changes`]), поэтому здесь грузятся ВСЕ шесть видов человека, а не только надетый — вид после сборки добавить нельзя.
                let worn_suit = placements.get(placement_index).map_or(
                    crate::logic::people::SuitCode::Norm,
                    |placement| {
                        crate::level::scene::tactical::worn_suit(&placement.inventory, item_tables)
                    },
                );
                let skin =
                    worn_suit.body_skin(&person.skin, &person.suits, person.scuba.as_deref());
                let skin = skin.to_owned();
                let animations = person.animations.clone();
                let rows: [&str; 6] = [
                    &person.skin,
                    &person.suits[0],
                    &person.suits[1],
                    &person.suits[2],
                    &person.suits[3],
                    person.scuba.as_deref().unwrap_or(""),
                ];
                if !self.person_skin_kinds.contains_key(&placed.person) {
                    let assets = self.assets;
                    let units_shader = &self.tables.units_shader;
                    let mut kinds = [None; 6];
                    for (slot, row) in kinds.iter_mut().zip(rows) {
                        // Пустая строка `Suit`/`Scuba` — «модели нет»: {ПСК sub_449430} такой слот текущую модель не заменяет.
                        if row.is_empty() {
                            continue;
                        }
                        *slot = resolve_character_kind(
                            assets,
                            units_shader,
                            &skin_logical_path(row),
                            &mut self.kinds,
                            self.kind_base,
                            &mut self.kind_cache,
                            diagnostics,
                        );
                    }
                    self.person_skin_kinds.insert(placed.person.clone(), kinds);
                }
                (skin, animations)
            }
            Section::Traders => {
                let info = trader_table
                    .as_ref()
                    .and_then(|table| table.get(&placed.person))
                    .filter(|info| !info.skin.is_empty() && !info.animations.is_empty());
                let Some(info) = info else {
                    self.trader_skipped += 1;
                    diagnostics.insert(format!(
                        "population: trader {:?}: traders.txt gives no skin/animations pair",
                        placed.person
                    ));
                    return None;
                };
                (info.skin.clone(), info.animations.clone())
            }
            // Отсечено `match` выше: машина уходит своим путём.
            Section::Vehicles => return None,
        })
    }

    /// `-give` и активный предмет: колонка матрицы видов тела (`class`) и подмена в инвентаре.
    fn resolve_held_item(
        &mut self,
        placement_index: usize,
        placements: &mut [PopulationPlacement],
        _diagnostics: &mut BTreeSet<String>,
    ) -> (Option<hold::HeldItem>, WeaponClass) {
        let item_tables = &self.tables.item_tables;
        let give_override = &self.tables.give_override;
        let give_carried = &self.tables.give_carried;
        // `sub_548020`: АКТИВНЫЙ предмет выбирает колонку матрицы видов И проп в руке — оба из
        // ОДНОГО разбора живого инвентаря ([`Self::active_held_item`]; {ДИЗ 0x548098..0x548105}:
        // `sub_516A10(inv, 0x305)`, `sub_449850` ставит класс + имя модели, слот 3 не читается).
        // Колонки спавна не годятся: нанятый на другой карте боец приезжает с пустым
        // `SquadMember::items`, проп шёл бы за инвентарём, а колонка оставалась `Freehands`. Пустые
        // руки (или `hold_type` ничего не выбирает) — `Freehands` (`hold::weapon_class_of`).
        let held_item = placements
            .get(placement_index)
            .and_then(|entry| GameScene::active_held_item(entry, item_tables));
        // `-give`: подменяет разрешённое переопределение тем, что назвали `hands` ЭТОГО тела, но только если тело и так что-то держит (`give_override` побеждает через `.or`, неразрешённое имя — уже диагностировано — откатывается к своему).
        // Тело с пустыми руками остаётся `None`: гражданские/техника/торговцы вне досягаемости флага.
        let substituted = held_item.is_some() && give_override.is_some();
        let held_item = if held_item.is_some() {
            give_override.clone().or(held_item)
        } else {
            held_item
        };
        // Та же подмена в половине, которую читают бои (док функции, «Подмена доходит и до ИНВЕНТАРЯ»): те же тела и условие (`substituted`), охват не шире.
        if substituted {
            if let (Some(item), Some(entry)) =
                (give_carried.as_ref(), placements.get_mut(placement_index))
            {
                // `Group::Hands` — ОДИН слот (`death::GROUP_STARTS`), `insert` сообщает о полной группе, а не растёт: положенное таблицей спавна выносится первым — «подмена» значит ВМЕСТО своего оружия, не рядом.
                entry
                    .inventory
                    .drain_group(crate::logic::death::Group::Hands);
                if let Err(full) = entry
                    .inventory
                    .insert(crate::logic::death::Group::Hands, item.clone())
                {
                    _diagnostics.insert(format!("-give: {full}"));
                }
            }
        }
        let class = held_item
            .as_ref()
            .and_then(|item| item.class)
            .unwrap_or(hold::EMPTY_HANDS_CLASS);
        *self.class_counts.entry(class).or_default() += 1;
        (held_item, class)
    }

    /// Вид предмета в руке и виды всех носимых рукодержимых предметов (проп следует за активным предметом в рантайме).
    fn resolve_prop_kinds(
        &mut self,
        placement_index: usize,
        placements: &mut [PopulationPlacement],
        held_item: &Option<hold::HeldItem>,
        diagnostics: &mut BTreeSet<String>,
    ) -> Option<usize> {
        let assets = self.assets;
        let item_tables = &self.tables.item_tables;
        let units_shader = &self.tables.units_shader;
        // Проп — обычный вид персонажа (тот же `.SKIN`-читатель, материалы `units.shader`, дедуп по нормализованному пути): 20 тел с одним оружием делят ОДИН меш/текстуру/индекс-буфер.
        // Проп без разрешившегося скина диагностируется `resolve_character_kind`, тело остаётся безоружным на экране, а не проваливается.
        let held_kind = held_item
            .as_ref()
            .and_then(|item| item.skin_logical.as_deref())
            .and_then(|skin_logical| {
                resolve_character_kind(
                    assets,
                    units_shader,
                    skin_logical,
                    &mut self.kinds,
                    self.kind_base,
                    &mut self.kind_cache,
                    diagnostics,
                )
            });
        // То же разрешение по каждому носимому предмету: проп следует за АКТИВНЫМ предметом в рантайме (`GraphHuman` слот 9 читает `sub_516A10(inv, 0x305)`, не слот 3 — [`LevelData::prop_kinds`]).
        // `.SKIN` стоит держать только для рукодержимых классов: whitelist группы 3 `sub_52D0E0` — ровно то, из чего предмет может быть активным и нарисованным.
        // Карта ключуется МОДЕЛЬЮ на весь уровень: что тело несёт, решает лишь, какие модели загрузятся, а не кто их рисует; ключ по слоту протухал, как только предмет переезжал.
        let carried_props: Vec<(String, crate::logic::items::ItemKind)> = placements
            .get(placement_index)
            .map(|entry| {
                entry
                    .inventory
                    // `Group::Everything` — слот 1 до конца, ВКЛЮЧАЯ руки (слот 3): кольцо их исключает, эта карта не должна (на руки откатывается активный предмет).
                    .iter_group(crate::logic::death::Group::Everything)
                    .filter(|(_slot, item)| carried::fits_in_hands(item))
                    .filter_map(|(_slot, item)| Some((item.sys_name()?.to_owned(), item.table()?)))
                    .collect()
            })
            .unwrap_or_default();
        for (sys_name, kind) in carried_props {
            // `resolve_as`, а не `resolve`: ТАБЛИЦА известна из варианта `Carried`, ничего не угадывается (`hold::resolve` ошибается на `fiery_grenade`); `GameScene::prop_kind_of` делает те же два шага при отрисовке.
            let Some(resolved) = hold::resolve_as(item_tables, &sys_name, kind) else {
                continue;
            };
            let Some(skin_logical) = resolved.skin_logical.as_deref() else {
                continue;
            };
            if let Some(prop_kind) = resolve_character_kind(
                assets,
                units_shader,
                skin_logical,
                &mut self.kinds,
                self.kind_base,
                &mut self.kind_cache,
                diagnostics,
            ) {
                self.prop_kinds
                    .insert(skin_logical.to_lowercase(), prop_kind);
            }
        }
        if let Some(entry) = placements.get_mut(placement_index) {
            // С чем будет построен рендерер: разница в `GameScene::render` меряется от этого, поэтому тело, чей активный предмет — тот, с которым оно появилось, оверрайд не пушит.
            entry.drawn_prop_kind = held_kind;
        }
        held_kind
    }

    /// Скорости четырёх ячеек походки, счётчики клипов бега и `can_run` — обратно в место тела.
    #[allow(clippy::too_many_arguments)]
    fn record_gait_speeds(
        &self,
        placement_index: usize,
        placed: &PlacedCharacter,
        placements: &mut [PopulationPlacement],
        idle_pools: &BodyPools,
        body_animations: &str,
        class: WeaponClass,
        diagnostics: &mut BTreeSet<String>,
    ) {
        let anispeed = self.anispeed;
        let item_tables = &self.tables.item_tables;
        let item_sets = &self.tables.item_sets;
        // Замер корневого движения `logic::movement::walking_speed` по ПЕРВОМУ клипу пула `Walk` (`PopulationPlacement::walk_speed`: любой клип пула равноценен, нужно ОДНО детерминированное число).
        // `None` при пустом пуле — диагностируется: тело без замеряемой скорости нельзя отправить по маршруту.
        let walk_speed = match idle_pools.stand.walk.first() {
            Some(clip) => Some(movement::walking_speed(clip, anispeed)),
            None => {
                diagnostics.insert(format!(
                    "population: species {:?}: SimpleStand/{class:?}/Walk cell resolved no clip -- \
                     this body has no measurable walking speed and cannot be sent on a route",
                    body_animations
                ));
                None
            }
        };
        // Скорости трёх других ячеек — так же: `Run` стоя и обе строки в блоке `Sit`. Пустой пул тут НЕ диагностируется: у большинства поставочных ячеек клипа бега нет (166 из 272 ячеек `Sit`/`Run` пусты,
        // у целых видов блок `Sit` пуст — замер), и `can_run`/откат `Stay` приседа превращают это в вето и откат рендера, а не в сбой.
        let measure = |pool: &Arc<[Arc<Clip>]>| {
            pool.first()
                .map(|clip| movement::walking_speed(clip, anispeed))
        };
        let run_speed = measure(&idle_pools.stand.run);
        let crouch_walk_speed = measure(&idle_pools.crouch.walk);
        let crouch_run_speed = measure(&idle_pools.crouch.run);
        // Клип-слагаемое `can_run` — свойство ячейки `(стойка, класс, Run)`: хранятся счётчики обоих блоков стоек, вердикт пересчитывается при смене стойки (`PopulationPlacement::run_clips_by_stance`).
        let run_clips_by_stance = [idle_pools.stand.run.len(), idle_pools.crouch.run.len()];
        // `sub_514A70` по надетой броне, колонке матрицы видов и тому, нашёл ли `Run` СТОЯЧЕГО блока хоть что-то (стоя — потому что с неё тело стартует; `movepoints::can_run`).
        let can_run = movepoints::can_run(
            movepoints::wears_scuba(placed, item_tables, item_sets),
            class,
            run_clips_by_stance[0],
        );
        if let Some(entry) = placements.get_mut(placement_index) {
            entry.walk_speed = walk_speed;
            entry.run_speed = run_speed;
            entry.crouch_walk_speed = crouch_walk_speed;
            entry.crouch_run_speed = crouch_run_speed;
            entry.run_clips_by_stance = run_clips_by_stance;
            entry.can_run = can_run;
            entry.weapon_class = Some(class);
            // Снимок пути `species/*.txt`; единственный читатель — [`GameScene::reread_weapon_class`].
            entry.animations = body_animations.to_owned();
        }
    }

    /// Дописывает персонажа: блок клипов той стойки, в которой тело реально стоит; единственный бросок генератора на тело.
    #[allow(clippy::too_many_arguments)]
    fn push_character(
        &mut self,
        placement_index: usize,
        placed: &PlacedCharacter,
        placements: &[PopulationPlacement],
        idle_pools: BodyPools,
        kind: usize,
        held_kind: Option<usize>,
        rng: &mut Lehmer,
    ) {
        if let Some(slot) = self.stance_pools.get_mut(placement_index) {
            *slot = Some(idle_pools.clone());
        }
        let rng_seed = rng.next_below(SEED_DRAW_RANGE);
        if let Some(slot) = self.drawn.get_mut(placement_index) {
            *slot = Some(self.characters.len());
        }
        // Блок клипов той стойки, в которой тело РЕАЛЬНО стоит (выбор `GameScene::set_stance`, `sub_449800`, на загрузке): значимо для приехавшего присевшим бойца, у остальных всё `SimpleStand`.
        // `crouch.stay` непуст гарантированно (`BodyPools::crouch`: пустой блок `Sit` откатывается к стоячему `Stay`).
        let block = if placements
            .get(placement_index)
            .is_some_and(|entry| entry.stance.is_crouching())
        {
            idle_pools.crouch
        } else {
            idle_pools.stand
        };
        self.characters.push(PlacedCharacterInstance {
            kind,
            clip_pool: block.stay,
            lazy_clip_pool: block.lazy,
            walk_clip_pool: block.walk,
            run_clip_pool: block.run,
            turn_clip_pool: block.turn,
            shoot_clip_pool: block.shoot,
            shoot_recoil_clip_pool: block.shoot_recoil,
            hurt_clip_pool: block.hurt,
            fall_clip_pool: block.fall,
            death_clip_pool: block.death,
            position: placed.position,
            facing_degrees: placed.facing_degrees,
            rng_seed,
            held_kind,
        });
    }

    /// Строка сводки загрузки по населению.
    fn summary(&self, squad: &Squad, squad_landed: usize) -> String {
        let (tech_drawn, tech_skipped) = (self.tech_drawn, self.tech_skipped);
        let (trader_skipped, people_skipped) = (self.trader_skipped, self.people_skipped);
        // Сколько тел получили проп в руку — единственный видимый без кадра след; считается по ПРИНЯТЫМ телам: тело, чей пул клипов не разрешился после пропа, пропущено целиком и не считается.
        let held_drawn = self
            .characters
            .iter()
            .filter(|character| character.held_kind.is_some())
            .count();

        // В порядке `WeaponClass::ALL` (колонки поставки), потому что `WeaponClass: Ord` следует ему.
        let classes: Vec<String> = self
            .class_counts
            .iter()
            .map(|(class, count)| format!("{class:?}={count}"))
            .collect();
        let summary = format!(
            "{} bodies ({} kinds), {held_drawn} armed, {tech_drawn} tech drawn, \
         {tech_skipped} tech skipped, {trader_skipped} traders skipped, \
         {people_skipped} people skipped, squad={} ({squad_landed} landed), classes[{}]",
            self.characters.len(),
            self.kinds.len(),
            squad.len(),
            classes.join(" "),
        );
        summary
    }
}

/// Вторая половина восстановления позы: ПОХОДКА, только после цикла видов, потому что её вето читает `can_run`.
fn restore_arrived_gaits(
    squad_bodies: &[usize],
    carried_poses: &[(movepoints::Gait, movepoints::Stance)],
    placements: &mut [PopulationPlacement],
    unit_inv: &Option<unit_inv::UnitInv>,
) {
    for (&index, &(gait, _)) in squad_bodies.iter().zip(carried_poses.iter()) {
        let entry = &mut placements[index];
        // `sub_514A70` под ту стойку, в которой тело реально приехало (цикл считал для стоячего блока `run_clips_by_stance[0]`, а приехать можно присевшим); то же делает `GameScene::set_stance` шагом 3.
        entry.can_run = entry.can_run_in(entry.stance);
        // ⛔ Через `sub_545F70`, а не присваиванием: вето «может ли тело бежать» (снаряжение, скафандр, нет клипа `Run`) обязано пережить переезд и молча заменить бег шагом перегруженному бойцу — перенос позы гасить его не должен.
        entry.gait = movepoints::set_gait(entry.gait, gait, entry.can_run).gait;
        let (stance, gait) = (entry.stance, entry.gait);
        if let (Some(unit_inv), Some(movement)) = (unit_inv.as_ref(), entry.movement.as_mut()) {
            // `sub_583730` — та же формула, что перезапускают `GameScene::set_gait`/`set_stance`. Снимок `mp_per_hex` взят при «шаг / стоя» (`character_movement`), а тело приехало в другой позе:
            // иначе бег стоил бы как шаг, присед — как стойка, и подсветка дальности врала бы на первом ходу новой карты.
            movement.mp_per_hex =
                movepoints::mp_per_hex(movement.dexterity, stance, gait, unit_inv);
        }
    }
}
