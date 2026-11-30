//! Загрузка уровня: заселение (`load_population`), сидячие места, таблицы ИИ и фракций.

use crate::level::assets::LevelAssets;
use crate::level::scene::*;
use crate::logic::placement::PopulationPlacement;

pub(super) mod msav_import;
mod tables;
pub(in crate::level::scene) use tables::*;
mod landing;
use landing::*;
mod placement_build;
use placement_build::*;
mod body_drawing;
pub(in crate::level::scene) use body_drawing::prewarm_level_bodies;
use body_drawing::*;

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
/// строки `team == "player"` приехавших бойцов не ставятся (`DoNotSpawnTeammateRule`), прочие люди
/// стороны игрока из таблицы вступают в отряд следом за приехавшими; отряд ставится на клетки перехода ([`crate::logic::squad::land`]) ДО обычного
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
        None => PopulationTables::load_for_arrival(
            assets,
            level_name,
            give,
            diagnostics,
            incoming.is_some(),
        ),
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
    // В большом отряде запасные клетки нужны людям, не стенам. Проверка
    // перед уходом гарантировала место для каждого, если высаживать пешком.
    let large_arrival =
        incoming.filter(|arrival| arrival.squad.len() > squad::NORMAL_RECRUIT_LIMIT);
    if large_arrival.is_some() {
        for (at, cell) in grid.hexes.iter().enumerate() {
            if hex::hex_is_solid(cell) {
                occupied.claim(at);
            }
        }
    }
    let before_vehicles = large_arrival.map(|_| (occupied.clone(), *rng));
    let (mut carried_vehicles, mut unplaced_vehicles) = land_carried_vehicles(
        grid,
        incoming,
        registry,
        &tables.people,
        &mut occupied,
        rng,
        diagnostics,
    );
    // {РЕШ YOLO} Экипаж увезённой машины встаёт на её клетку и остаётся внутри.
    let mut car_seats: BTreeMap<usize, (usize, f32)> = carried_vehicles
        .iter()
        .map(|(placed, slot)| (*slot, (placed.hex, placed.facing_degrees)))
        .collect();
    let seat_for = |member: &squad::SquadMember, seats: &BTreeMap<usize, (usize, f32)>| {
        member
            .body
            .and_then(|body| registry.payload(body))
            .and_then(Body::carrier)
            .and_then(|carrier| seats.get(&carrier).copied())
    };
    if let (Some(arrival), Some((before, rng_before))) = (large_arrival, before_vehicles) {
        let walking = arrival
            .squad
            .members
            .iter()
            .filter(|member| seat_for(member, &car_seats).is_none())
            .count();
        if (0..grid.hexes.len())
            .filter(|&at| occupied.is_free(at))
            .take(walking)
            .count()
            < walking
        {
            // Отказ от машин, а не от людей: экипаж займёт отдельные клетки.
            unplaced_vehicles.extend(carried_vehicles.drain(..).map(|(_, slot)| slot));
            car_seats.clear();
            *rng = rng_before;
            occupied = before;
            diagnostics.insert(
                "squad: не хватило места для техники и отряда; отряд прибыл пешком".to_owned(),
            );
        }
    }
    let mut landed = land_arrived_squad(
        grid,
        incoming,
        |member| seat_for(member, &car_seats),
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
    let mut squad = match incoming {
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
    // Люди стороны игрока из таблицы этой карты (за приехавшими, `[squad_landed..]`) вступают в отряд следом за приехавшими.
    let joined_from_table: Vec<usize> = if incoming.is_some() {
        placed_bodies
            .iter()
            .enumerate()
            .skip(squad_landed)
            .filter(|(_, body)| body.section == Section::People && Squad::is_member(body))
            .map(|(index, _)| index)
            .collect()
    } else {
        Vec::new()
    };
    for &index in &joined_from_table {
        squad.join_from_table(&placed_bodies[index]);
    }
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
        &joined_from_table,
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
    drawing.prewarm(&placed_bodies, &placements, trader_table.as_ref());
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
            // Люди стороны игрока из таблицы ОСТАЮТСЯ: приехавших бойцов проход уже не поставил (`DoNotSpawnTeammateRule`, [`register_landed_squad`]), а прочие встают за игрока, как у оригинала (крысы `bik14`/`bik22` на delichi_l3 — только из таблицы).
            // Техника и торговцы стороны игрока по-прежнему выбрасываются — {РЕШ} порта: правило тиммейта у оригинала только для людей, повторная машина отряда не воспроизводится.
            if Squad::is_member(&body) && body.section != Section::People {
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
        // «Своё» тело таблицы — на стартовой карте отряд, на карте с приехавшим отрядом — вступивший из таблицы (`joined_from_table`): оба получают сторону `0x04`.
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
