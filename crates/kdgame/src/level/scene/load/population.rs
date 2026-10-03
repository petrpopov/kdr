//! Загрузка уровня: заселение (`load_population`), сидячие места, таблицы ИИ и фракций.

use crate::level::scene::*;

/// Результат [`load_population`]: наборы скин+материал, расставленные тела, строка отчёта загрузки и отряд, с которым кончается эта загрузка (как он решается — в доке поля `squad` у [`GameScene`]).
pub(in crate::level::scene) struct PopulationAssembly {
    pub(in crate::level::scene) kinds: Vec<CharacterKindInput>,
    pub(in crate::level::scene) characters: Vec<PlacedCharacterInstance>,
    pub(in crate::level::scene) summary: String,
    pub(in crate::level::scene) squad: Squad,
    /// По одному индексу прохода на члена [`Self::squad`] — где тело бойца лежит в списке, который садит [`seat_bodies`]. Пусто — «привязку не трогать» (деградировавшая загрузка).
    pub(in crate::level::scene) squad_member_bodies: Vec<Option<usize>>,
    /// Номера, которые тела отряда УЖЕ носят в живом реестре (индекс прохода → номер слота): [`seat_bodies`] обновляет по нему существующую запись, номер сущности переживает карту (`[ДИЗ 0x5107C0]`).
    pub(in crate::level::scene) preassigned: BTreeMap<usize, usize>,
    /// Каждое расставленное тело, сведённое к `hex`/`team`/`section` ([`GameScene::bodies`]).
    pub(in crate::level::scene) placements: Vec<PopulationPlacement>,
    /// Кеш клипов прохода: сцена продлевает им свой ([`GameScene::clip_caches`]), чтобы смена класса оружия (`GameScene::reread_weapon_class`) не перечитывала `.SKEL` с диска.
    pub(in crate::level::scene) clip_caches: ClipCaches,
    /// ⛔ `placements` и `characters` — РАЗНЫЕ нумерации: для индекса из [`Self::placements`] здесь индекс в [`Self::characters`] (`None` — тело не рисуется). Заполняется тем же циклом.
    /// Замер (`h_house` → `china_town`, конец хода): `placements=71`, `characters=68` — три торговца (`toru`, `samlee`, `doshi`) не рисуются, отрядный боец стоит в `placements[70]` и `characters[67]`:
    /// пуш `set_character_transform_override(70, …)` уходил в пустоту (логически шёл, фигурка стояла). На `h_house` (31/31, торговцев нет) перекоса нет — баг проявлялся только после перехода.
    /// Числа — в нумерации ДО `R4a1`. Поле параллельно [`Self::placements`]; номера сущностей раздаёт [`seat_bodies`].
    pub(in crate::level::scene) drawn: Vec<Option<usize>>,
    /// Константы `Scripts/pol/unit_inv.txt` этой загрузки, чтобы [`GameScene::set_gait`] переоценивал гекс тела (`sub_583730`) без перечитывания. `None`, когда файл не загрузился (`Copy`-структура из одиннадцати `f32`, [`crate::logic::unit_inv::UnitInv`]).
    pub(in crate::level::scene) unit_inv: Option<unit_inv::UnitInv>,
    /// Разрешённые пулы клипов обоих блоков стоек по каждому телу, параллельно `placements`; `None` — тело без вида (техника, торговец, провал скина). [`GameScene::set_stance`] отдаёт их рендеру при приседании/вставании (`sub_449800`, [`BodyPools`]).
    pub(in crate::level::scene) stance_pools: Vec<Option<BodyPools>>,
    /// Таблицы предметов этой загрузки, которыми владеет сцена: носимый предмет хранит `sys_name` ([`crate::logic::carried`]), его разрешение нужно живыми на весь уровень.
    pub(in crate::level::scene) item_tables: ItemTables,
    /// `item_sets.txt` этого захода рядом с [`Self::item_tables`]: контейнер резолвится через него после загрузки ([`Self::use_object_at_cursor`]), скан bring-квеста — по имени набора (`crate::logic::bring::resolve_set_checks`).
    pub(in crate::level::scene) item_sets: ItemSets,
    /// Пороги уровней (`Scripts/Logic/levelups.txt`), с которыми созданы компоненты опыта расстановки; сцена держит их для начислений.
    pub(in crate::level::scene) level_thresholds: crate::logic::experience::LevelThresholds,
    /// Каждый `hold_model`, разрешённый в рисуемый вид, по нижнерегистровому логическому пути `.SKIN` ([`GameScene::prop_kinds`]).
    /// На уровень, а не на тело: одинаковое оружие у двух тел — ОДИН вид (кеш `resolve_character_kind`), а копия на тело не отвечала бы за перенесённый предмет.
    pub(in crate::level::scene) prop_kinds: BTreeMap<String, usize>,
    /// `alignment.txt`: ИИ спрашивает его каждый кадр каждого хода компьютера ([`GameScene::alignment`]).
    pub(in crate::level::scene) alignment: alignment::Alignment,
    /// `panic.txt` ([`GameScene::panic_table`]).
    pub(in crate::level::scene) panic_table: panic::PanicTable,
    /// Ассортимент каждого посаженного торговца — бросок [`crate::logic::trade::assortment`] из [`populate_into_with_difficulty`], ключ — индексы [`Self::placements`]
    /// (перекладывается, когда приехавший отряд фильтрует/переупорядочивает население; см. [`load_population`]).
    pub(in crate::level::scene) trader_stock: BTreeMap<usize, Vec<carried::Carried>>,
    /// Общий список сущностей этой загрузки: запись на каждое тело из [`Self::placements`], нагрузка — индекс тела.
    /// Порядок итогового списка (сначала приехавший отряд, потом население): у движка к проходу расстановки отряд в реестре уже лежит (блок `R3` в [`load_population`]).
    pub(in crate::level::scene) entities: registry::Registry<usize>,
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
/// Выбор дефолта — [`GameScene::hidden_movement_checkboxes`]. SHOOT-биты намеренно отсутствуют: сопоставитель их не читает (`crate::logic::hidden_movement`, это дефект поставки, а не пропуск).
pub(in crate::level::scene) const ALL_MOVES_SHOWN: u32 = hidden_movement::ENEMY_MOVE
    | hidden_movement::FRIEND_MOVE
    | hidden_movement::NEUTRAL_MOVE
    | hidden_movement::CIVILIAN_VEHICLE_MOVE
    | hidden_movement::CIVILIAN_HUMAN_MOVE;

/// Три данные-управляемых члена формулы выстрела, снятые с записей стрелка.
/// `sub_527930` читает их сам: угол конуса — `WeaponInfo+0x98` (`0x527985 movss xmm0,[eax+0x98]`, колонка `max_scatter`, дефолт `10.0f`), спад точности — `falloff_level` патрона (`ammo+0x7C`, загрузчик `sub_53DE10`),
/// спад урона — код доп. урона боеприпаса через manager+52 / bullet+52 в коэффициент `sub_584750`. Цепочки и диапазоны — `docs/superpowers/specs/2026-09-05-kdr80-shot-damage-full-tract.md` §2.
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

/// Параметры СЦЕНАРНОГО прохода заселения (`spawnz(X)`) сверх загрузки уровня.
/// Их наличие превращает [`load_population`] из слота 11 спавнера (`sub_54DD60`, загрузка уровня) в слот 12 (`sub_54B490`, его зовёт `PoL::SpawnAct::execute`): входы оригинала различаются только фазой выбора и списком правил.
///
/// # Заселение уровня ([`load_population`]; док стоит здесь)
///
/// Разрешает всё население: каждое тело `crate::logic::spawn_runtime::populate` превращается в [`PlacedCharacterInstance`] поверх дедуплицированных [`CharacterKindInput`].
/// ОДИН проход спавна с фазой кампании (`0` без `-phase`): загрузчик уровня доходит до спавнера слотом 11 `sub_54DD60`, он один раз (`0x54E294`) зовёт `sub_549BC0(builder, rules, zoneMap, dword_70FD68)`
/// ([ПСК] `sub_54DD60`; [ДАН] синглтон `dword_70FD74` зовётся слотом 11 из `sub_50C4C0:215` и больше ниоткуда). Проход тянет из ГСЧ уровня ([`level_population_seed`]) и заполняет [`Occupancy`],
/// из которой отряд `crate::logic::squad::land` УЖЕ брал: приехавший отряд садится ДО прохода (`[ДИЗ]`: `0x54E267` против `0x54E294`) — результат детерминирован по уровню и фазе.
/// ⛔ Второй проход с `phase == -1` перед ним был багом (на `h_house` 21 враг вместо 7): `-1` — литерал слота 12 (`sub_54B490`, `PoL::SpawnAct` = `spawnz(X)`), в `sub_54AA10` он выбирает строки с ПУСТОЙ фазой
/// ([`crate::logic::spawn_runtime::phase_matches`]); «фаза N» и «пустая фаза» не пересекаются и покрывают таблицу, два прохода ставили ВСЮ таблицу (`7 + 14 = 21`, по корпусу 118 лишних тел, 100 враждебных).
/// Строки с пустой фазой ставит только скрипт.
/// [`Section::People`] и [`Section::Vehicles`] рисуются одним путём скинового меша (машина, дрон, ворота — полная модель с семью действиями, джойн через `Scripts/species/vehicle.txt`, [`resolve_vehicle_body`]);
/// [`Section::Traders`] пропускаются (для личности торговца нет скина/вида, `spawn_runtime`). Тело, чья цепочка skin/species/clip не разрешилась, пропускается с диагностикой; счёт — в [`PopulationAssembly::summary`].
/// Класс оружия берётся из ЖИВОГО инвентаря ([`GameScene::active_held_item`], один ответ для обеих половин `sub_548020`), а не из колонок спавна: боец, нанятый на другой карте, приезжает с пустым `SquadMember::items`.
/// Курс тела — [`crate::logic::spawn_runtime::PlacedCharacter::facing_degrees`] как есть: час циферблата становится углом в токенизаторе `direction` (`crate::logic::spawn_runtime::parse_direction_arcs`, `sub_54A140`: `-(h + 6) * 30`);
/// конверсия здесь вернула бы «нет данных о направлении» отрядного бойца как двенадцать часов.
///
/// # Перенос отряда
///
/// `incoming` — `Some` на каждой загрузке [`GameScene::go_through_exit`], иначе `None`. При `Some`:
/// * собственные строки `team == "player"` этого уровня выпадают из населения ([`Squad::is_member`]), иначе отряд задвоился бы;
/// * отряд ставится на клетки перехода ([`crate::logic::squad::land`]) ДО обычного прохода, из той же [`Occupancy`]. `[ДИЗ]` `sub_54DD60`: `0x54E267` кладёт на шину событие 1
///   (`UsualLevelEnter`, обработчик `sub_5107C0` лишь пересаживает существующие тела), и только `0x54E294` зовёт `sub_549BC0`; приехавшие идут в тот же цикл разрешения видов и идут ПЕРВЫМИ, как у оригинала;
/// * [`PopulationAssembly::squad`] — тот же [`Squad`] без изменений.
/// При `None` население не меняется (`team == "player"` рисуется как любая строка), а [`PopulationAssembly::squad`] ФОРМИРУЕТСЯ из них ([`Squad::form`]) для будущего перехода.
///
/// # `-give`
///
/// ⚠️ Отладочный шов порта: у флага нет оригинала ([`crate::core::cli::LaunchOptions::give`]); описано поведение ПОРТА.
/// `give` ([`DebugOptions::give`]) разрешается один раз по [`ItemTables`] ([`hold::resolve_holdable`], НЕ `hold::resolve`: порядок его таблицы отдаёт `fiery_grenade` как ПАТРОН).
/// Телам, чья `hands`-резолюция ([`hold::held_item`]) — `Some`, подставляется этот предмет перед выбором колонки матрицы видов и пропа `.SKIN`, так что обе половины `sub_548020` (`hold`) видят подмену.
/// Тело без разрешившихся `hands` не трогается. Неразрешимое `give` диагностируется один раз и ведёт себя как `None`.
/// Подмена доходит и до ИНВЕНТАРЯ: боевой слой читает [`PopulationPlacement::inventory`], а не [`hold::HeldItem`] (выстрел и бросок спрашивают [`GameScene::active_item_slot`] = карман [`crate::logic::death::Group::Hands`]),
/// поэтому у тех же тел карман `Group::Hands` очищается ([`crate::logic::death::Inventory::drain_group`]) и получает выданный предмет; вид [`carried::Carried`] выводится из [`crate::logic::items::ItemKind`] от `hold::resolve`
/// ([`carried::Carried::from_kind`]; выданное оружие ПУСТОЕ). Имя без выводимого вида (`equipment.txt` с `type = -`: ключи, кейсы) диагностируется, тогда меняется только модель в руках.
pub(in crate::level::scene) struct ScriptedSpawn<'a> {
    /// `sys_id` из акта: `SpawnOnlyWithSysId(X)` плюс литерал фазы `-1` — весь набор правил (`crate::logic::spawn_runtime::spawn_by_sys_id`).
    pub(in crate::level::scene) sys_id: &'a str,
    /// ЖИВАЯ занятость карты ([`GameScene::live_occupancy`]): посаженное скриптом тело не садится на гекс, где кто-то стоит.
    pub(in crate::level::scene) occupied: Occupancy,
}

/// Заселение уровня (полный док — над [`ScriptedSpawn`]). Генератор приходит снаружи: у движка он один на процесс (`crate::logic::rng`), его несёт сцена через все загрузки.
#[allow(clippy::too_many_arguments)]
pub(in crate::level::scene) fn load_population(
    assets: &Assets,
    level_name: &str,
    grid: &Grid,
    phase: i32,
    incoming: Option<&Incoming>,
    give: Option<&str>,
    system_config: &SystemConfig,
    scripted: Option<ScriptedSpawn<'_>>,
    rng: &mut Lehmer,
    diagnostics: &mut BTreeSet<String>,
    // Живой реестр запуска, из которого снимаются ТЕЛА приехавшего отряда ([`SquadMember::body`] — номера слота этого реестра; держатель — [`super::entities`]).
    registry: &registry::Registry<Body>,
    // Живой синглтон убитых — формула сложности читает из него killed (Count,
    // find-or-create), правила 2/3 цепочки `sub_50C4C0` — поимённые вета героев и торговцев.
    kills: &mut crate::logic::kills::Kills,
    // U7: «сколько уже живёт» — счёт реестра НА МОМЕНТ события 4 (до сноса захода),
    // снятый вызывающим ([`spawn_bar_total`]/[ДИЗ sub_510530]); и приёмник полосы, в который
    // летят шаги второй половины. На скриптовом проходе (slot 12) полосы нет — бар к тому
    // моменту уже разрушен вместе с конструктором `UsualLogicFrame`.
    living_at_spawn_start: i32,
    progress: LoadProgressSink<'_>,
) -> PopulationAssembly {
    // U7: полоса второй половины живёт только на проходе ЗАГРУЗКИ уровня (slot 11).
    let bar = scripted.is_none();
    if bar {
        // `0x50C649` — «игроки инициализированы», локально 0.1 → глобально 0.55, текста нет.
        progress(ProgressTick::Logic(LogicStage::PlayersReady, 0.1));
    }
    let carried_or_empty = || incoming.map_or_else(Squad::default, |value| value.squad.clone());
    let empty = |squad: Squad| PopulationAssembly {
        kinds: Vec::new(),
        characters: Vec::new(),
        summary: "none".to_owned(),
        squad,
        placements: Vec::new(),
        drawn: Vec::new(),
        // No body was placed at all, so there is nothing whose hex price could ever be recomputed
        // -- see `PopulationAssembly::unit_inv`.
        unit_inv: None,
        stance_pools: Vec::new(),
        item_tables: ItemTables::default(),
        item_sets: ItemSets::default(),
        level_thresholds: crate::logic::experience::LevelThresholds::parse(b"0")
            .expect("порог 0 читается"),
        prop_kinds: BTreeMap::new(),
        alignment: alignment::Alignment::default(),
        panic_table: panic::PanicTable::default(),
        trader_stock: BTreeMap::new(),
        // Ни одного тела не поставлено -- регистрировать нечего.
        entities: registry::Registry::new(),
        clip_caches: ClipCaches::default(),
        // ⛔ Пустые списки здесь ОБОЗНАЧАЮТ «привязку не трогать»: в вызове посадки конструктора
        // `zip` со списком членов отряда оборвётся сразу, и номера [`SquadMember::body`] останутся
        // при бойцах — их тела пережили сносы захода и лежат в живом реестре, хотя посадить их на
        // эту (нечитаемую) карту нечего.
        squad_member_bodies: Vec::new(),
        preassigned: BTreeMap::new(),
    };
    let people = match PeopleTables::load(assets) {
        Ok(people) => people,
        Err(error) => {
            diagnostics.insert(format!("no population: {error}"));
            return empty(carried_or_empty());
        }
    };
    // Пороги уровней `Scripts/Logic/levelups.txt` ≙ синглтон `sub_52BA60`
    // (`sub_524FB0` читает файл по имени из `[ДАН 0x703800]`, строка за строкой в int).
    // Нечитаемый файл — та же деградация, что у остальных таблиц выше: диагностика и
    // единственный порог 0, т.е. у всех уровень 0 и повышение не приходит никогда.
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
    // M8 (B2): the biography `HeroInfoScreen` shows lives in the OVERLAY, not in the table.
    // `people.txt`'s own `description` column reads `-` on all 166 rows (measured), and the real
    // text is `people.<sys_name>.description` in `Scripts/pol/locale2.txt` (317 `people.*` keys).
    // `PeopleTables::localize` deliberately does not fold it into `PersonInfo::description` -- its
    // own doc says so, and says the reason is that no screen existed to show it. One does now, so
    // the screen's own loader reads the overlay directly, exactly as that note prescribed.
    let locale2 = crate::logic::locale2::Locale2::load_or_empty(assets);
    let table = match load_spawn_table(assets, level_name) {
        Ok(table) => table,
        Err(error) => {
            diagnostics.insert(format!("no population: cannot read spawn table: {error}"));
            return empty(carried_or_empty());
        }
    };
    let units_shader_bytes = match assets.environment_shader_bytes(UNITS_SHADER_PATH) {
        Ok(bytes) => bytes,
        Err(error) => {
            diagnostics.insert(format!("no population: {UNITS_SHADER_PATH}: {error}"));
            return empty(carried_or_empty());
        }
    };
    let units_shader = match ShaderFile::parse_bytes(&units_shader_bytes) {
        Ok(shader) => shader,
        Err(error) => {
            diagnostics.insert(format!("no population: {UNITS_SHADER_PATH}: {error}"));
            return empty(carried_or_empty());
        }
    };

    // M4 phase A: what a body holds decides which `species/*.txt` COLUMN its clips come from
    // (`crate::logic::hold`). A table that will not load is diagnosed and replaced with an empty
    // one rather than failing the level -- every body then resolves to
    // `hold::EMPTY_HANDS_CLASS`, exactly the behavior this port had before the class existed.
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
    // A spawn table's `hands` cell names an `item_sets.txt` SET, never an item directly
    // (`crate::logic::hold::hands_item_name`'s own doc measures this) -- without the sets no body
    // resolves a weapon at all, so an unreadable file is diagnosed the same way.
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
    // `-give <sys_name>`: resolved ONCE here, against the SAME `item_tables` every body's
    // own `hands` slot resolves against, rather than once per body -- see this function's own
    // "`-give`" doc section above for the substitution rule and
    // `crate::core::cli::LaunchOptions::give` for why the flag exists at all. `None` either
    // because `-give` was not given, or because the name it named resolves nowhere -- the two
    // are told apart below so the second one is diagnosed instead of silently doing nothing.
    // NOT `hold::resolve`: its `ItemTables::kind_of` hop answers `Ammo` for `fiery_grenade`
    // (both tables carry it), and `ammunition.txt` has no `hold_model`/`hold_type` column at all
    // -- so `-give fiery_grenade` used to resolve to "holds nothing, changes no class" and, since
    // this commit's inventory half, would have put a CARTRIDGE in a hand. `resolve_holdable`
    // tries exactly the three tables this flag's own diagnostic below already names.
    let give_override = give.and_then(|name| hold::resolve_holdable(&item_tables, name));
    if let Some(name) = give {
        if give_override.is_none() {
            diagnostics.insert(format!(
                "-give {name:?}: not a known item sys_name (checked weapons.txt/grenades.txt/\
                 equipment.txt); every armed body keeps its own original weapon"
            ));
        }
    }
    // ...и ВТОРАЯ половина той же подмены: предмет, который ляжет телу в руки как
    // `carried::Carried`, а не только как модель (см. раздел «Подмена доходит и до ИНВЕНТАРЯ»
    // в доке этой функции). Собирается здесь по той же причине, что и `give_override`: один раз
    // на уровень, из ТОЙ ЖЕ `item_tables`, а не на каждое тело. Вид берётся из `HeldItem::kind`,
    // то есть из таблицы, где `hold::resolve` имя нашёл.
    let give_carried = give_override
        .as_ref()
        .and_then(|item| carried::Carried::from_kind(&item.sys_name, item.kind, &item_tables));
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

    // Сценарный проход приносит ЖИВУЮ занятость карты, загрузка уровня стартует с пустого набора ([`ScriptedSpawn`]). Генератор в обоих случаях один — переданный вызывающим (у движка один на процесс).
    let (scripted_sys_id, scripted_occupancy) = match scripted {
        Some(pass) => (Some(pass.sys_id), Some(pass.occupied)),
        None => (None, None),
    };
    // ОДНА `Occupancy` на загрузку: посадка приехавшего отряда берёт из неё первой, единственный проход спавна заполняет остаток из ТОГО ЖЕ набора — никто не сядет на гекс другого.
    let mut occupied = scripted_occupancy.unwrap_or_else(|| Occupancy::new(grid.hexes.len()));
    // `sub_549F10` читает `game.type` и отдаёт `sub_50D980`, который масштабирует `quantity` каждой записи спавна ДО расстановки.
    // Читается здесь, чтобы комбо сложности экрана опций доходило до уровня; в поставочном `system.cfg` ключа нет, и стоковые данные дают `DEFAULT_GAME_TYPE` (2 = Hard), как регистрирует оригинал.
    // `SystemConfig::int` (а не `get_int().unwrap_or(...)`) падает в зарегистрированный дефолт `sub_4908A0`; `system_config` — параметр, не чтение с диска посреди загрузки ([`GameScene::load_from_bytes_with_trace_and_phase_and_incoming`]).
    let difficulty = Difficulty::from_config_int(system_config.int("game.type"));
    // ≙ `game.anispeed` (`0x441FE4`): скорость корневого движения ниже = `длина клипа / anispeed`, число обязано совпадать с `GameScene::anispeed` у рендерера.
    let anispeed = system_config.float("game.anispeed");
    // Приехавший отряд занимает клетки ДО прохода расстановки.
    // `[ДИЗ]` `sub_54DD60`, проход расстановки уровня (слот 11); адреса от `sub_54DD60` говорят только про ПОРЯДОК двух рассылок:
    // ```asm
    // 0x0054e242  push 4                       ; событие 4 — размеры полосы загрузки
    // 0x0054e25b  call 0x50f660                ; разослать по шине
    // 0x0054e267  push 1                       ; событие 1 — UsualLevelEnter, ПЕРЕСАДКА ОТРЯДА
    // 0x0054e274  call 0x50f660                ; разослать по шине
    // 0x0054e294  call 0x549bc0                ; и ТОЛЬКО ТЕПЕРЬ расстановка населения
    // 0x0054e29b  push 5                       ; событие 5
    // ```
    // `[ДИЗ 0x5107C0…0x510A1E]` обработчик события 1 (`UsualLevelEnter`, слот 1, `0x5107C0`) — другая функция: ни одного создания сущности; бойцов высаживают из техники, роботов и чужих удаляют,
    // каждому оставшемуся выбирают клетку и угол и ставят на сетку.
    // `[ВЫВ]` у оригинала клетки точки входа достаются отряду первыми, население карты садится вокруг. Меняется только ПОРЯДОК (набор `occupied` и генератор те же; `squad::land` — те же аргументы;
    // когда `squad::land` заведёт генератор внутрь, посадка первой сдвигает поток жребиев расстановки).
    // `[ВЫВ]` Порядок тел в итоговом списке — оттуда же: тела отряда СУЩЕСТВУЮТ к `0x54E294`, а тела населения этот вызов ещё не создал, поэтому `placed_bodies` начинается с `landed`.
    // ⚠️ Это `[ВЫВ]`, не `[ДИЗ]`: порядок обхода живых тел у движка не замерян (снят только порядок ДВУХ вызовов, `0x54E267` раньше `0x54E294`); «кто раньше создан, тот раньше в списке» — рассуждение порта.
    // Расходиться может там, где порядок номеров на что-то влияет; сегодня такое место одно — ключи `trader_stock`, они пересчитываются (`a_traders_stock_still_belongs_to_the_trader_when_a_squad_arrives`).
    let landed: Vec<PlacedCharacter> = match incoming {
        Some(value) => {
            let landing_hexes = value
                .landing_point
                .map(|point| CrossingPoints::from_grid(grid).hexes(point).to_vec())
                .unwrap_or_default();
            // ⛔ `land` умеет сесть и без участка входа, но три причины пустого участка у неё неразличимы, а одна — ПОЛОМКА; разделить их может только вызывающий (у него `landing_point` и `diagnostics`).
            //
            // | `landing_point` | участок | что это |
            // |---|---|---|
            // | `None` | пуст | односторонний переход, 7 из 87 — известное свойство данных |
            // | `Some(N)` | пуст | **точка входа объявлена, а сетка её клеток не несёт — битые данные** |
            // | `Some(N)` | непуст | норма |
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
            // Генератор ТОТ ЖЕ, что уйдёт в расстановку ниже: `land` берёт из него клетку и угол каждому приехавшему (`[ДИЗ 0x51096F…0x5109F6]`, `squad::land`),
            // поэтому посадка первой сдвигает поток жребиев расстановки — у оригинала оба обработчика тянут из одной пары `.data`.
            let landed = squad::land(&value.squad, grid, &landing_hexes, &mut occupied, rng);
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
    };
    let squad_landed = landed.len();
    // `R9` (`sub_50BC40`): реестр уровня начинается ДО прохода расстановки, отряд в нём первым; конструктор `DoNotSpawnTeammateRule` снимает имена с ЭТОГО обхода (`begin(0x100, 4, 0x3B0000)` по реестру на момент загрузки).
    // Содержимое на поставочных данных то же, что список `landed` (записи `0..squad_landed`), но узел обязан быть «строка → маска».
    let mut entities: registry::Registry<usize> = registry::Registry::new();
    for index in 0..squad_landed {
        // Приехавший боец — всегда человек: `squad::land` сажает только их.
        entities.add(
            registry::EntityWord::created(registry::KIND_PEOPLE)
                .with_team(registry::TEAM_PLAYER_SQUAD),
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
    // Событие 4 «сколько всего» — `[ДИЗ sub_510530]`. Знаменатель = «сколько уже живёт» (счёт от вызывающего, снят ДО сноса) + «сколько ещё создадут» — сумма `quantity` строк секции,
    // прошедших фазовый фильтр ([ДИЗ sub_548490]: people/traders/vehicles, БЕЗ сложности и БЕЗ свободных клеток); суммирование машинное, с заворотом, по строке за раз, как `v3 += v11`.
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
    // ЕДИНСТВЕННЫЙ проход спавна загрузки — с фазой кампании. `sub_54DD60` (слот 11, вход загрузчика `sub_50C4C0:215`) один раз зовёт `sub_549BC0(builder, rules, zoneMap, dword_70FD68)`
    // с глобалом фазы, а не сентинелом — [ПСК] `sub_54DD60`; [ДАН] по корпусу синглтон `dword_70FD74` зовётся слотом 11 только отсюда.
    // ...или слот 12 спавнера (`sub_54B490`) по `spawnz(X)`: та же таблица, сетка и цикл посадки, но ФАЗА — литерал `-1` («строки, которые ставит только скрипт») и список правил `SpawnOnlyWithSysId`.
    // Ни масштаба сложности, ни вето «убит раньше» на этом пути нет — форма оригинала, не пропуск (`crate::logic::spawn_runtime::spawn_by_sys_id`).
    let this_phase = match scripted_sys_id {
        Some(sys_id) => spawn_by_sys_id(&table, grid, &people, sys_id, rng, &mut occupied),
        None => populate_into_with_difficulty(
            &table,
            grid,
            &people,
            phase,
            rng,
            &mut occupied,
            difficulty,
            // `R9` (`sub_50BC40`, `DoNotSpawnTeammateRule`): имена — ОБХОДОМ РЕЕСТРА. `[ДИЗ 0x50C4C0:127]` `sub_50BC40(rule, 256, 4)`; конструктор правила
            // (`[ПСК 0x50BC40]`, подтверждён чтением) идёт `begin(256, 4, 0x3B0000)` по реестру на момент загрузки и складывает имена. Реестр заведён выше (отряд первым — `[ДИЗ 0x5107C0]`).
            &teammates,
            // Счётчики убитых и поимённые вето — тот же синглтон, что читает и ДОПОЛНЯЕТ этот проход (Count — find-or-create, `[ДИЗ 0x579199]`).
            kills,
        ),
    };
    for problem in &this_phase.problems {
        diagnostics.insert(format!("population: {problem}"));
    }
    // `trader_stock` ключуется индексом посаженного тела в том же списке, во что превращается `all_placed`: при единственном проходе это его собственная нумерация.
    // Ролл разворачивается в ОТДЕЛЬНЫЕ ЭКЗЕМПЛЯРЫ здесь: `TraderThingFactory` (внутренний `do/while` `sub_548730`) создаёт `count` отдельных `Thing`, иначе проданное терялось (D22).
    // Заводское заполнение одного экземпляра — `carried_for_stock` (пустой ствол, полная обойма; [`crate::logic::trade::assortment`]); предмет без имени в таблицах не создаётся (у оригинала нет объекта без `ThingInfo`).
    let mut trader_stock_all: BTreeMap<usize, Vec<carried::Carried>> = this_phase
        .trader_stock
        .into_iter()
        .map(|(index, rolled)| {
            let items = rolled
                .into_iter()
                .flat_map(|entry| {
                    let factory = carried_for_stock(&entry, &item_tables);
                    (0..entry.count).filter_map(move |_| factory.clone())
                })
                .collect();
            (index, items)
        })
        .collect();
    let all_placed: Vec<PlacedCharacter> = this_phase.placed;
    // U7: событие 3 на КАЖДОЕ поставленное тело — единственный движитель полосы
    // (`current += step`, показывается НОВОЕ current). Тики идут в порядке посадки — это
    // порядок списка тел, тот же, в котором оригинал дёргал колбэк билдера; бросков
    // генератора тик не тратит, поэтому «после прохода» и «между телами» дают одинаковые
    // значения доли. Замыкание — `lgc_init_entities` (0.91) и финальная 1.0, обе МИМО бара
    // диапазона `[0.1, 0.9]`, прямо на внешний ([ПСК sub_50C4C0]).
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
    // R3: реестр ПРОХОДА — каждое посаженное тело записью, нагрузка = его номер в `all_placed`
    // (`spawn_runtime::Population::registry`). Перенумеровывается в реестр УРОВНЯ ниже, тем же
    // выражением, что и ключи товара.
    let pass_entities: registry::Registry<usize> = this_phase.registry;

    let squad = match incoming {
        Some(value) => value.squad.clone(),
        None => Squad::form(&all_placed),
    };
    // Список тел и ключи товара возвращаются ОДНИМ выражением, вместе. Инвариант накопителя —
    // «ключ есть номер тела в ЭТОМ списке» (`PopulationAssembly::trader_stock`'s own doc), и пока
    // список и ключи собирались двумя отдельными шагами, держался он только тем, что `insert` шёл
    // ровно перед `push`. Так его видно типом.
    //
    // R3: третьим членом отсюда выходит ПЕРЕНУМЕРАЦИЯ — «тело номер N прохода расстановки
    // стало телом номер M итогового списка, либо не стало никем». Она нужна ровно тому же, чему
    // и пересчёт ключей товара: реестр сущностей ниже держит номер тела в ИТОГОВОМ списке, а
    // проход знает только свои собственные номера.
    /// Итог развилки «приехали / своя карта»: тела, ключи товара и перенумерация — одним типом,
    /// чтобы тройку было видно по имени, а не по трём строкам аннотации.
    type SeatedBodies = (
        Vec<PlacedCharacter>,
        BTreeMap<usize, Vec<carried::Carried>>,
        Vec<Option<usize>>,
    );
    let (placed_bodies, trader_stock, renumbered): SeatedBodies = if incoming.is_some() {
        // ⚠️ Условие — `incoming.is_some()`, а НЕ `landed.is_empty()`. Приехать может и пустой
        // отряд (переезд с карты, где он не сформировался), а фильтр строк «свой» ниже обязан
        // отработать всё равно: без него тела команды игрока из таблицы этой карты нарисуются
        // вторыми экземплярами.
        //
        // U4: приехавшие тела идут ПЕРВЫМИ -- обоснование в блоке `[ДИЗ]` выше, у самой
        // посадки. Именно поэтому пересчёт ключей `trader_stock_all` обязателен: номера тел
        // населения сдвигаются на длину отряда, и без пересчёта товар уехал бы не тому торговцу.
        //
        // A landing squad is never a trader, so only the squad prefix and the FILTER below can
        // move a trader's index -- built by hand (not `.filter().collect()`) so each kept body's
        // NEW index is known at the moment it is known, which is the only way to re-key
        // `trader_stock_all` without a second, brittle "guess which body this stock belonged to"
        // pass. `bodies.len()` already counts the squad prefix, so the shift comes out of the same
        // expression rather than out of a separate offset.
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
    };
    // ОБЩИЙ СПИСОК СУЩНОСТЕЙ уровня. `[ДИЗ 0x516550]` у движка — статический массив на 256 слотов (`0x70F648`), индекс слота ЕСТЬ номер сущности; тело попадает в него при создании
    // (`sub_516E90` — последний вызов каждой из трёх фабрик `EntityBuilder`), а к проходу расстановки приехавший отряд в нём уже лежит: заход на карту `sub_5107C0` не пересоздаёт его записи,
    // а сносит чужие (`sub_50B960(0x700, 0xFFFFFFFB, 0x3B0000)`). Поэтому отряд регистрируется ПЕРВЫМ, население — после, в порядке итогового списка.
    // Нагрузка записи — номер тела в `placed_bodies`, он же номер в `placements`.
    // Младший байт слова — СТОРОНА, её раздаёт проход расстановки по колонке `team` (`spawn_runtime::team_byte_for`: адреса трёх мест вызова слота 5 `EntityBuilder`, таблица парсера `sub_549160`).
    // Слово берётся из реестра ПРОХОДА со своей стороной, дописывается одно — `0x04` тем, кто на этой карте вступает в отряд.
    // `[ДИЗ 0x5C6780..0x5C67D8]` `0x04` ставится в момент ВСТУПЛЕНИЯ в отряд, а не при создании тела и не по тому, откуда игрок пришёл. Приём в отряд:
    // ```text
    // 0x5c678d  cmp esi, 4                 ; вступают в отряд игрока?
    // 0x5c6792  push 0x3b0000 / push esi / push 0x100
    // 0x5c67a1  call 0x516550 / 0x5c67a8 call 0x5205f0   ; begin(0x100, 4, 0x3B0000)
    // 0x5c67bd  cmp ecx,[eax+0xc] / 0x5c67c8 cmp ecx,[eax+0x10] ; отряд ещё пуст?
    // 0x5c67d8  call 0x5287f0              ; ВОТ ЗДЕСЬ телу переписывается младший байт
    // ```
    // а `sub_5287F0` кончается `[ДИЗ 0x528A3C..0x528A50]`:
    // ```text
    // 0x528a3e  call 0x516670   ; старый младший байт
    // 0x528a46  call 0x515a30   ; слово &= ~старый байт  -- младший байт обнулён
    // 0x528a50  call 0x518f80   ; слово |= новый байт
    // ```
    // Тело СОЗДАЁТСЯ фабрикой со словом `вид | 0x10001` и получает `0x04` отдельным вызовом. У порта вступление на своей карте — [`Squad::form`], её фильтр (`section == People && team == "player"`) повторён дословно.
    // `[ДАН]` Подтверждение с другой стороны: заход `sub_5107C0` зовёт `sub_50B960(0x700, 0xFFFFFFFB, 0x3B0000)` — сносит всех с битом в младшем байте, кроме `0x04`;
    // оставь порт стартовому отряду умолчание `0x01`, снос вынес бы его при первом переходе: одно тело не может нести разное слово в зависимости от того, как игрок попал на карту.
    // Регистрация отряда поднята выше, к проходу расстановки (реестр обязан быть к конструктору `DoNotSpawnTeammateRule`). Здесь слова вида берутся из реестра ПРОХОДА, а не выводятся заново из секции —
    // единственный источник; младший байт дописывается ровно тем телам, что только что вступили в отряд.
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
    // `hex`/`team`/`section` каждого тела снимаются здесь, ДО цикла, потребляющего `placed_bodies`: тело с неразрешившимися skin/species/clip всё равно занимает гекс
    // и годится в кандидаты `GameScene::squad_anchor_hex`, хотя не станет рисуемым [`PlacedCharacterInstance`] (у того нет ни `hex`, ни `team`).
    let mut placements: Vec<PopulationPlacement> = placed_bodies
        .iter()
        .map(|body| {
            // `None`, когда `unit_inv.txt` не загрузился или `body.person` — имя из `tech.txt`/торговца, а не `people.txt` (`character_movement`, `PopulationPlacement::movement`).
            // Тело из `tech.txt` получает свой снимок: очки хода прямо из колонки `movepoints` и цена гекса `VehicleMoveStrategy`; путь людей техника обслужить не может.
            let movement = movepoints::vehicle_movement(&body.person, &people).or_else(|| {
                unit_inv.as_ref().and_then(|inv| {
                    movepoints::character_movement(
                        body,
                        &people,
                        &item_tables,
                        &item_sets,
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
            let inventory = carried::carry(&loadout::equip(&item_sets, &item_tables, body));
            // Второе слагаемое каждого сопротивления оригинала: три геттера складывают два поля (`sub_5166E0` шок, `sub_516480` пламя, `sub_516410` электро — `crate::logic::implants`), без этого `implants::Bonuses` был недостижим вне тестов.
            // ⚠️ ПСК: какие карманы вносят вклад — чтение порта, не восстановленный факт (писатель поля бонусов оригинала не найден). `Group::Implants` — карман, который заполняет колонка `implants`
            // (замер: `anna` на `club_out` несёт `(+ auto_medikit antishocker antishocker antishocker brain_accelarator)`, `oilrill` на `science` три `thermoregulator`), `Group::Body` — потому что `item_sets.txt` может вложить `implant(...)` в набор колонки `body`.
            // Голова, колени, рюкзак НЕ читаются (аптечка в кармане колена несётся, а не надета); `Bonuses::from_worn` отбрасывает всё с `status` не `always`.
            let worn = implants::Bonuses::from_worn(
                inventory
                    .iter_group(crate::logic::death::Group::Body)
                    .chain(inventory.iter_group(crate::logic::death::Group::Implants))
                    .filter_map(|(_slot, item)| item.equipment(&item_tables)),
            );
            PopulationPlacement {
                hex: body.hex,
                // `view_bone` из `people.txt`: `PeopleTables` функцию не переживает, а камера «из глаз» нуждается в имени каждый кадр. Пустое имя у `tech.txt` (`TechInfo::view_bone` — `Option`) = «нет кости, остаться на свободной камере»:
                // `sub_4B7C10` отказывает, когда `sub_444E70(mesh, name)` ничего не находит.
                view_bone: people
                    .people
                    .get(&body.person)
                    .map(|person| person.view_bone.clone())
                    .or_else(|| {
                        people
                            .tech
                            .get(&body.person)
                            .and_then(|tech| tech.view_bone.clone())
                    })
                    .unwrap_or_default(),
                is_vehicle: people.tech.contains_key(&body.person),
                tech_weapon: people
                    .tech
                    .get(&body.person)
                    .filter(|tech| tech.is_armed())
                    .map(TechInfo::as_weapon),
                // Читается с той же строки `tech.txt`, что `tech_weapon`: `as_weapon` его роняет (`PopulationPlacement::tech_hit_effect`). Не фильтруется `is_armed`: ячейка безоружной строки пуста (замер: все 47).
                tech_hit_effect: people
                    .tech
                    .get(&body.person)
                    .map_or_else(String::new, |tech| tech.hit_effect.clone()),
                // Три колонки смерти техники с той же строки `tech.txt`, что `tech_hit_effect` (§5.3/§5.4): таблицы закрываются.
                tech_death_effect: people
                    .tech
                    .get(&body.person)
                    .map_or_else(String::new, |tech| tech.death_effect.clone()),
                tech_death_damage: people
                    .tech
                    .get(&body.person)
                    .map_or_else(TechDamage::default, |tech| tech.death_damage),
                tech_death_radius: people
                    .tech
                    .get(&body.person)
                    .map_or(0.0, |tech| tech.death_radius),
                // Колонка `size` из `tech.txt`, переведённая через собственные несортированные коды размера движка (`PopulationPlacement::footprint_rings`). Человека в `people.tech` нет — остаётся `0`, как у оригинала.
                footprint_rings: people
                    .tech
                    .get(&body.person)
                    .map_or(0, |tech| tech.size.occupied_rings()),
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
                wisdom: people
                    .people
                    .get(&body.person)
                    .map_or(0, |person| person.wisdom),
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
                rank: people
                    .people
                    .get(&body.person)
                    .map_or(0, |person| person.rank),
                // Вес «опасности» боевой темы (`danger_points`): человек и техника читают свою колонку, торговцу (нет ни в people, ни в tech) — 0.
                danger_points: if let Some(person) = people.people.get(&body.person) {
                    person.danger_points
                } else {
                    people
                        .tech
                        .get(&body.person)
                        .map_or(0, |tech| tech.danger_points)
                },
                // Колонка `type`: снимок, потому что таблицы закрываются, а `recompute_alert_stances` спрашивает роль на каждом пересчёте (`R7`).
                role: people.people.get(&body.person).map(|person| person.role),
                // См. `PopulationPlacement::cannot_dismiss`. Тело не из `people.txt` (техника, торговец) остаётся `false` («выгнать можно»), в отряд всё равно не вступает.
                cannot_dismiss: people
                    .people
                    .get(&body.person)
                    .is_some_and(|person| person.cannot_dismiss),
                // Три колонки `tech.txt`, которые читает взлом. Человека в `people.tech` нет — `false`/`0`/`0`, как нашли бы геттеры оригинала.
                is_robot: people
                    .tech
                    .get(&body.person)
                    .is_some_and(|tech| hack::is_robot(tech.kind)),
                // Та же колонка, второе её значение — `sub_517340`.
                is_tech: people
                    .tech
                    .get(&body.person)
                    .is_some_and(|tech| hack::is_tech(tech.kind)),
                intelligence: people
                    .tech
                    .get(&body.person)
                    .map_or(0, |tech| tech.intelligence),
                experience_for_hack: people
                    .tech
                    .get(&body.person)
                    .map_or(0, |tech| tech.experience_for_hack),
                // Две колонки носителя (`прототип+0x5C` и `прототип+0x60`), снятые по той же причине. Человек и торговец в `people.tech` не лежат — нули: посадить в них нельзя, вместимость обязана быть СТРОГО больше экипажа.
                carrier_capacity: people
                    .tech
                    .get(&body.person)
                    .map_or(0, |tech| tech.capacity),
                driver_skill_required: people.tech.get(&body.person).map_or(0, |tech| tech.drive),
                // Живой баланс начинает ход полным (`PopulationPlacement::current_mp`); `None` ровно у тел, у которых `movement` — `None`.
                current_mp: movement.as_ref().map(|movement| movement.turn_start_mp),
                // Поля шагов начала хода (`PopulationPlacement::mp_correction`/`periodic_damage`): писателя нет ни у оригинала (UNRESOLVED), ни у порта — всегда 0 при загрузке; механизм в `begin_side_turn` спит.
                mp_correction: 0,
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
                wears_scuba: movepoints::wears_scuba(body, &item_tables, &item_sets),
                // Семь колонок спавна становятся живым инвентарём по слотам здесь и больше нигде — последнее место, где существует `PlacedCharacter::items`.
                inventory,
                // Объект хранилища оригинала обнулён: `+72` = `0` (источник предметов — руки), курсора у стратегии ещё нет.
                fast_access: false,
                fast_access_slot: None,
                // Заполняется ниже, в том же цикле людей, что разрешает вид тела: списка видов здесь ещё нет. Тело, не дошедшее до записи (техника, торговец, провал skin), остаётся без пропа — его оно и рисует.
                drawn_prop_kind: None,
                said_weapon_voices: 0,
                // `label` → `ai.txt` → `subteam` — ЕДИНСТВЕННЫЙ писатель имени подкоманды ≙ `[ПСК 0x5526E0:130..143, ДИЗ 0x5527D4/0x5527DC]`: контекст создаётся из колонки `subteam` файла `Scripts/Spawn/ai.txt`,
                // `none` и пустая строка контекста НЕ создают, без ворот по стороне. Ветка «стороне игрока — `"player"`» была изобретением порта: у оригинала тело стороны 4 с `none` контекста не получает,
                // а ключ стороны `4` во враждебности — литерал `"player"` со стека `sub_5767A0`.
                // [ДАН] по всем `Scripts/Spawn/*.txt` у восьми строк с `team=player` (`h_house`, `cybercenter` ×3, `prison` ×3, `h_sandbox`) label `some_label` → `ai.txt none`.
                subteam: ai_table
                    .get(&body.label)
                    .map(|row| row.subteam.as_str())
                    .filter(|subteam| *subteam != "none")
                    .map_or(String::new(), str::to_owned),
                behaviour: ai_table
                    .get(&body.label)
                    .map_or(ai_table::Behaviour::None, |row| row.behaviour.clone()),
                morale: match body.section {
                    Section::People => people.people.get(&body.person).map(|person| person.morale),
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
                    Section::People => people
                        .people
                        .get(&body.person)
                        .map(|person| person.accuracy as f32),
                    Section::Vehicles | Section::Traders => None,
                },
                // Записанные базы для пересчёта ран (`sub_526BE0` читает запись, не канал) — снимок тем же местом, что сами каналы.
                record_accuracy: people
                    .people
                    .get(&body.person)
                    .map_or(0, |person| person.accuracy),
                record_dexterity: people
                    .people
                    .get(&body.person)
                    .map_or(0, |person| person.dexterity),
                // Две метательные характеристики с той же строки и тем же матчем секции (`PopulationPlacement::strength`: что оригинал прибавляет к силе, чего порт не может).
                strength: match body.section {
                    Section::People => people
                        .people
                        .get(&body.person)
                        .map(|person| person.strength),
                    Section::Vehicles | Section::Traders => None,
                },
                dexterity: match body.section {
                    Section::People => people
                        .people
                        .get(&body.person)
                        .map(|person| person.dexterity),
                    Section::Vehicles | Section::Traders => None,
                },
                reaction: match body.section {
                    Section::People => people
                        .people
                        .get(&body.person)
                        .map(|person| person.reaction),
                    Section::Vehicles | Section::Traders => None,
                },
                mechanics: match body.section {
                    Section::People => people
                        .people
                        .get(&body.person)
                        .map(|person| person.mechanics),
                    Section::Vehicles | Section::Traders => None,
                },
                // База `people.txt` ПЛЮС бонус надетого: именно это возвращают все три геттера оригинала. Без зажима: у `damage::resisted` его тоже нет, итог выше `100` превращает удар в лечение,
                // и достичь этого могут только импланты (`implants`; `oilrill` даёт `10 + 3*45 = 145` пламени по строке `science.txt`).
                resistances: match body.section {
                    Section::People => {
                        let row = people.people.get(&body.person);
                        worn.resistances(
                            row.map_or(0, |person| person.shock_res),
                            row.map_or(0, |person| person.electric_res),
                            row.map_or(0, |person| person.flame_res),
                        )
                    }
                    // У техники/торговца в `tech.txt` колонок сопротивления нет (замер: заголовка `*_res` нет), надетого порт не моделирует: оба слагаемых нули, сумма `Resistances::default()`.
                    Section::Vehicles | Section::Traders => damage::Resistances::default(),
                },
                can_run: false,
                weapon_class: None,
                // Наполняется циклом разовых тел ниже: колонка известна только там, где разрешаются пулы.
                animations: String::new(),
                // Читается с той же строки `people`/`tech`, что `movement`/`character_movement`; `Section::Traders` и неразрешённый `sys_name` дают `None`, как `crate::logic::vision::spectator_for`.
                sight: match body.section {
                    Section::People => people
                        .people
                        .get(&body.person)
                        .map(|person| (person.sight_radius as f32, person.sight_angle as f32)),
                    Section::Vehicles => people
                        .tech
                        .get(&body.person)
                        .map(|tech| (tech.sight_radius as f32, tech.sight_angle as f32)),
                    Section::Traders => None,
                },
                // Тот же матч секции, что у `sight`, по колонке `health` (`PopulationPlacement::health`); свежее тело цело (`Health::full`).
                // Торговец получает [`TRADER_HEALTH`] (решение порта: величины в данных движка нет). Без пула все три пути урона молча отказывали торговцу (гейт `fire_between`, `apply_bullet_arrival`, фильтр жертв `detonate_grenade`): Ctrl-огонь не делал ничего.
                health: match body.section {
                    Section::People => people
                        .people
                        .get(&body.person)
                        .map(|person| health::Health::full(person.health)),
                    Section::Vehicles => people
                        .tech
                        .get(&body.person)
                        .map(|tech| health::Health::full(tech.health)),
                    Section::Traders => Some(health::Health::full(TRADER_HEALTH)),
                },
                // Опыт/уровень/очки/мораль — только людям; `Experience::at_spawn` повторяет `sub_511DF0` + `[ДИЗ 0x511EF3..0x511F07]` (базовые уровни `base_levelup`, нулевые очки, полная мораль).
                experience: match body.section {
                    Section::People => people.people.get(&body.person).map(|person| {
                        crate::logic::experience::Experience::at_spawn(person, &level_thresholds)
                    }),
                    Section::Vehicles | Section::Traders => None,
                },
                // Цена смерти — колонка `experience` человека либо `expirience_for_kill` техники (`sub_50F7F0` берёт слотом 5/7).
                exp_for_kill: match body.section {
                    Section::People => people
                        .people
                        .get(&body.person)
                        .map_or(0, |person| person.experience),
                    Section::Vehicles => people
                        .tech
                        .get(&body.person)
                        .map_or(0, |tech| tech.experience_for_kill),
                    Section::Traders => 0,
                },
                // `fibre` и `levelup_rise` — только людям: штраф морали (`sub_5274C0`) и очки за уровень (`sub_527530`).
                fibre: people
                    .people
                    .get(&body.person)
                    .map_or(0.0, |person| person.fibre),
                levelup_rise: people
                    .people
                    .get(&body.person)
                    .map_or(0, |person| person.levelup_rise),
                // Режим, с которого стартует каждое тело (`PopulationPlacement::fire_mode`: поле тела, не сцены).
                fire_mode: accuracy::FireMode::Aimed,
                // Свежее тело цело, `sub_526B50` и так сбрасывает пять слотов при полном здоровье: штраф нулевой по обоим путям.
                stat_penalties: crate::logic::treatment::StatPenalties::default(),
                // Ни одного шага сквозь огонь — счётчик `strategy[+88]` тела.
                fire_steps: 0,
                // Жив.
                corpse: None,
                // На уровне; `disappear(X)` — единственное, что это меняет.
                // Оверлей, не таблица (см. комментарий к `locale2`): сначала `people`, затем `tech`, как все поиски строк в этом литерале; нет ключа — пустая биография, как у оригинала (`Locale2::field` без запасного значения).
                // Третьим — торговцы, по тем же [ДИЗ], что у `display_name` ниже: traders-загрузчик `sub_57D900` кладёт «traders.»+sys+«.description» в те же +28 записи вида
                // ([ДИЗ] 0x57dad1: `push 0x694404` («traders.»), `push 0x6905a4` (».description") → `operator=` на `[esi+0x1c]`).
                description: {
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
                },
                // Имя для строки реплики — из УЖЕ локализованных таблиц (`load` зовёт `localize`): `people`, затем `tech`, затем торговцы.
                // У оригинала запись вида одна на все три вида тел (`EntityInfo`: +4 sys_name / +16 имя / +28 описание; `HumanInfo`/`TraderInfo` — наследники [RTTI]), и КАЖДЫЙ загрузчик кладёт локализованное имя в те же +16:
                // people-загрузчик `sub_5193A0` ([ДИЗ] 0x519625: `call 0x5c31a0` (locale2::get «people.»+sys+«.name») → `lea ecx,[ebx+0x10]` → `operator=`), tech-загрузчик `sub_51A610`,
                // traders-загрузчик `sub_57D900` ([ДИЗ] 0x57da97: locale2::get «traders.»+sys+«.name» → `lea ecx,[esi+0x10]` → `operator=`). `sub_52B5B0` возвращает +16 (`return this+16`),
                // реплика — всегда «имя + ": " + текст» ([ДИЗ] 0x550FFD…0x55102A, разделитель 0x692BCC), в том числе для секции Traders.
                // Без traders-поиска имя пустое (« : текст») у samlee, toru, doshi, toshi, tom, mila, chris, mary, rob. Имена торговцев с people.txt/tech.txt не пересекаются (166+59 поставочных строк), хвост меняет ответ только им.
                display_name: people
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
                    .unwrap_or_default(),
            }
        })
        .collect();

    // Поза (походка + стойка) приехавшего отряда: тела порт СОБРАЛ ЗАНОВО, и `+44`/`+48` приходится восстанавливать (оригиналу нечего: `UsualLevelEnter` слот 1, `sub_5107C0`, не конструирует сущностей — размещает существующие).
    // Две оси разведены по времени, порядок обязателен:
    // * стойка — здесь, ДО цикла резолва: от неё зависят вето `sub_514A70` (клетка `Run` ТЕКУЩЕЙ стойки, `PopulationPlacement::run_clips_by_stance`) и блок клипов рендера (`Sit` или `SimpleStand`) в момент `characters.push`;
    // * походка — ПОСЛЕ цикла: её вето читает `can_run`, который цикл только что посчитал.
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
    // Тело приехавшего бойца — ТО ЖЕ САМОЕ, а не собранное заново. `[ДИЗ 0x5107C0]`: `UsualLevelEnter` сущностей не конструирует. Реестр — статический массив на 256 слотов, один на запуск;
    // заход сносит чужих двумя проходами (`sub_50B960(0x700, ~4, 0x3B0000)` и `sub_50B960(~0x100, 0xFF, 0x3B0000)`), остальных ПЕРЕСТАВЛЯЕТ обходом `sub_5205F0(0x700, 0xFF, 0x3B0000)`:
    // слот 8 сажает на точку входа, слот 11 разворачивает на случайный угол. Здоровье, рюкзак, опыт не трогаются.
    // `R8`: тело берётся ЖИВЫМ из реестра по номеру слота [`SquadMember::body`], пережившему переход в держателе ([`super::entities`]). Из НОВОЙ сборки телу достаётся то, что принадлежит этой карте: место, строка таблицы, кэш рендера.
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
            // Память боя (в кого стреляли, куда бежать докладывать) — номера тел ПРОШЛОЙ карты.
            fresh.shot_at_from = None;
            fresh.reported_enemy_at = None;
            fresh.reported_enemy_reporter = None;
            fresh.civilian_point = None;
        }
    }
    for (&index, &(_, stance)) in squad_bodies.iter().zip(carried_poses.iter()) {
        let entry = &mut placements[index];
        // `sub_514AF0` (скафандр): в скафандре не приседают. Тело приезжает стоя, как сделал бы оригинал, откажи он в приседе на этой карте.
        if stance.is_crouching() && !entry.can_crouch() {
            continue;
        }
        entry.stance = stance;
    }

    // `R8`: связка «член отряда → тело» переезжает БЕЗ переприсвоения; вторая половина — в возврате ниже (окончательный номер выдаёт посадка [`seat_bodies`] в конструкторе сцены):
    // * `preassigned` — номера, которые тело УЖЕ носит в живом реестре ([`super::entities`]): посадка обновляет запись в его слоте. `[ДИЗ 0x5107C0]` слот 8/11 ПЕРЕСТАВЛЯЮТ тела, записи не пересоздают;
    // * `squad_member_bodies` — по одному ИНДЕКСУ прохода на члена отряда, в порядке `members`: у приехавшего `0..squad_landed` (посадка `squad::land`); у отряда этой карты — индексы строк `team == "player"` в порядке [`Squad::form`].
    //   По нему и карте посадки конструктор пишет [`SquadMember::body`].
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

    let mut kinds: Vec<CharacterKindInput> = Vec::new();
    let mut kind_cache: BTreeMap<String, usize> = BTreeMap::new();
    // ПРОП-половина `kind_cache`: только модели, которые называет предмет, чтобы [`GameScene::prop_kind_of`] не ответил скином ТЕЛА с тем же путём. Заполняется в цикле людей ниже.
    let mut prop_kinds: BTreeMap<String, usize> = BTreeMap::new();
    let mut clip_caches = ClipCaches {
        pools: BTreeMap::new(),
        clips: BTreeMap::new(),
        species: BTreeMap::new(),
    };
    // Параллельно `placements`; `None` у тел без разрешённого вида (техника, торговец, провал скина), заполняется в цикле людей ниже. Становится `Body::stance_pools` в записи реестра (кладёт `seat_bodies`); `BodyPools` — зачем уровень держит оба блока поз.
    let mut stance_pools: Vec<Option<BodyPools>> = (0..placements.len()).map(|_| None).collect();
    let mut characters: Vec<PlacedCharacterInstance> = Vec::new();
    // ⛔ `placements[i]` и `characters[i]` — НЕ одно тело: торговцы и сбои резолва пропускают `characters.push`, нумерации расходятся с первого пропуска (`PopulationAssembly::drawn`).
    let mut drawn: Vec<Option<usize>> = vec![None; placements.len()];
    let (mut tech_skipped, mut trader_skipped, mut people_skipped) = (0usize, 0usize, 0usize);
    // В какую колонку матрицы видов попало каждое тело — для сводки загрузки (единственное место, где класс от экипировки виден без рендера).
    let mut class_counts: BTreeMap<WeaponClass, usize> = BTreeMap::new();

    let mut tech_drawn = 0usize;
    // Таблица торговцев нужна здесь: торговец тоже рисуется. Читается только при наличии хоть одной строки секции `traders`.
    let trader_table = if placed_bodies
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
    };
    // `.enumerate()` по тому же порядку `placed_bodies`, из которого собраны `placements`: так `walk_speed` пишется обратно в `placements[placement_index]` без второго ключа
    // (`hex`/`record` недостаточно уникальны: тела строки с `quantity > 1` делят `record`).
    for (placement_index, placed) in placed_bodies.into_iter().enumerate() {
        match placed.section {
            // Тело из `tech.txt` — полная скиновая модель с теми же семью действиями, что у человека, но джойн через `species/vehicle.txt`, а не колонку `animations` (`logic::people`).
            Section::Vehicles => {
                // Скорость ходьбы техники возвращается отсюда, замеренная по её `Walk` ([`resolve_vehicle_idle_pools`]).
                let mut vehicle_walk_speed = None;
                // Слот, в который ляжет тело при успехе: `resolve_vehicle_body` делает РОВНО один `characters.push`, только на пути `true`.
                let drawn_slot = characters.len();
                if resolve_vehicle_body(
                    assets,
                    &units_shader,
                    &people,
                    &placed,
                    &mut kinds,
                    &mut kind_cache,
                    &mut clip_caches,
                    rng,
                    &mut characters,
                    &mut vehicle_walk_speed,
                    anispeed,
                    diagnostics,
                ) {
                    tech_drawn += 1;
                    if let Some(slot) = drawn.get_mut(placement_index) {
                        *slot = Some(drawn_slot);
                    }
                    if let Some(entry) = placements.get_mut(placement_index) {
                        entry.walk_speed = vehicle_walk_speed;
                    }
                } else {
                    tech_skipped += 1;
                }
                continue;
            }
            // Торговец рисуется тем же путём, что и человек: [ДАН] `Scripts/Logic/traders.txt` несёт `skin` и `animations` на каждую из пятнадцати колонок (`samlee` → скин `samlee`, виды `scripts/species/dwarf.txt`),
            // порт их разбирал (`TraderInfo::skin`/`TraderInfo::animations`), но не читал: тело размещалось, логика его знала, а фигуры не было (замер владельца: «Сам-Ли не оказалось в доме» на `china_town`, три торговца).
            Section::Traders | Section::People => {}
        }
        // Откуда модель и виды движений: секция решает ТАБЛИЦУ, дальше путь один.
        let (body_skin, body_animations) = match placed.section {
            Section::People => {
                let Some(person) = people.people.get(&placed.person) else {
                    // Защитно: `populate` уже проверил имя по `people.people`, на реальных данных недостижимо; диагностируемый пропуск вместо panic/`.expect` (данные без паник).
                    people_skipped += 1;
                    diagnostics.insert(format!(
                        "population: record {}: {:?} vanished from people.txt after placement",
                        placed.record, placed.person
                    ));
                    continue;
                };
                // Скин тела по надетой броне — `[ДИЗ sub_548020]` бит 2 (+0x1C): `sub_520630(&it, 2, 0x10)` = первый предмет ГРУППЫ 2 (Body) класса 16; нет брони → код 1 (`norm`, базовый `skin`),
                // есть → `sub_4714C0(info)` = колонка `suit` брони (`ArmorInfo+0x64`, коды `sub_535750`: norm/suit1..4/scuba). Код → одна из шести строк `HumanInfo` (`sub_5193A0`: skin, Suit1..4, Scuba; порт — `SuitCode::body_skin`).
                // Оригинал пересчитывает при каждой смене брони (`sub_5479D0` → `sub_449430`); при загрузке хватает одного выбора — экипировка спавна уже разложена.
                let worn_suit = placements
                    .get(placement_index)
                    .and_then(|placement| {
                        placement
                            .inventory
                            .iter_group(crate::logic::death::Group::Body)
                            .find_map(|(_, item)| item.armor(&item_tables))
                    })
                    .map(|armor| crate::logic::people::SuitCode::parse(&armor.suit))
                    .unwrap_or(crate::logic::people::SuitCode::Norm);
                let skin =
                    worn_suit.body_skin(&person.skin, &person.suits, person.scuba.as_deref());
                (skin.to_owned(), person.animations.clone())
            }
            Section::Traders => {
                let info = trader_table
                    .as_ref()
                    .and_then(|table| table.get(&placed.person))
                    .filter(|info| !info.skin.is_empty() && !info.animations.is_empty());
                let Some(info) = info else {
                    trader_skipped += 1;
                    diagnostics.insert(format!(
                        "population: trader {:?}: traders.txt gives no skin/animations pair",
                        placed.person
                    ));
                    continue;
                };
                (info.skin.clone(), info.animations.clone())
            }
            // Отсечено `match` выше: машина уходит своим путём.
            Section::Vehicles => continue,
        };
        let Some(kind) = resolve_character_kind(
            assets,
            &units_shader,
            &skin_logical_path(&body_skin),
            &mut kinds,
            &mut kind_cache,
            diagnostics,
        ) else {
            if placed.section == Section::Traders {
                trader_skipped += 1;
            } else {
                people_skipped += 1;
            }
            continue;
        };
        // `sub_548020`: АКТИВНЫЙ предмет выбирает колонку матрицы видов И проп в руке — обе половины из ОДНОГО разбора живого инвентаря ([`Self::active_held_item`]; [ДИЗ 0x548098..0x548105]:
        // один вызов `sub_516A10(inv, 0x305)`, `sub_449850` ставит класс + имя модели, слот 3 не читается). Чтение колонок спавна было дефектом: боец, нанятый на другой карте, приезжает с пустым `SquadMember::items`,
        // а живая запись (R8) несёт оружие — проп шёл за инвентарём, колонка оставалась `Freehands` («дробовик в одной руке»). Для тела из таблицы ответы совпадают ([`crate::logic::loadout::equip`] кладёт руки из тех же ячеек).
        // Пустые руки (или предмет, чей `hold_type` ничего не выбирает) — `Freehands`, запасной путь `hold::weapon_class_of`.
        let held_item = placements
            .get(placement_index)
            .and_then(|entry| GameScene::active_held_item(entry, &item_tables));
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
                    diagnostics.insert(format!("-give: {full}"));
                }
            }
        }
        let class = held_item
            .as_ref()
            .and_then(|item| item.class)
            .unwrap_or(hold::EMPTY_HANDS_CLASS);
        *class_counts.entry(class).or_default() += 1;
        // Проп — обычный вид персонажа (тот же `.SKIN`-читатель, материалы `units.shader`, дедуп по нормализованному пути): 20 тел с одним оружием делят ОДИН меш/текстуру/индекс-буфер.
        // Проп без разрешившегося скина диагностируется `resolve_character_kind`, тело остаётся безоружным на экране, а не проваливается.
        let held_kind = held_item
            .as_ref()
            .and_then(|item| item.skin_logical.as_deref())
            .and_then(|skin_logical| {
                resolve_character_kind(
                    assets,
                    &units_shader,
                    skin_logical,
                    &mut kinds,
                    &mut kind_cache,
                    diagnostics,
                )
            });
        // То же разрешение по каждому носимому предмету: проп следует за АКТИВНЫМ предметом в рантайме (`GraphHuman` слот 9 читает `sub_516A10(inv, 0x305)`, не слот 3 — [`GameScene::prop_kinds`]).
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
            let Some(resolved) = hold::resolve_as(&item_tables, &sys_name, kind) else {
                continue;
            };
            let Some(skin_logical) = resolved.skin_logical.as_deref() else {
                continue;
            };
            if let Some(prop_kind) = resolve_character_kind(
                assets,
                &units_shader,
                skin_logical,
                &mut kinds,
                &mut kind_cache,
                diagnostics,
            ) {
                prop_kinds.insert(skin_logical.to_lowercase(), prop_kind);
            }
        }
        if let Some(entry) = placements.get_mut(placement_index) {
            // С чем будет построен рендерер: разница в `GameScene::render` меряется от этого, поэтому тело, чей активный предмет — тот, с которым оно появилось, оверрайд не пушит.
            entry.drawn_prop_kind = held_kind;
        }
        let Some(idle_pools) = resolve_idle_pools(
            assets,
            &body_animations,
            class,
            &mut clip_caches,
            diagnostics,
        ) else {
            if placed.section == Section::Traders {
                trader_skipped += 1;
            } else {
                people_skipped += 1;
            }
            continue;
        };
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
            movepoints::wears_scuba(&placed, &item_tables, &item_sets),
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
            entry.animations = body_animations.clone();
        }
        if let Some(slot) = stance_pools.get_mut(placement_index) {
            *slot = Some(idle_pools.clone());
        }
        let rng_seed = rng.next_below(SEED_DRAW_RANGE);
        if let Some(slot) = drawn.get_mut(placement_index) {
            *slot = Some(characters.len());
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
        characters.push(PlacedCharacterInstance {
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

    // Вторая половина восстановления позы (первая — стойка, до цикла): ПОХОДКА, только теперь, потому что её вето читает `can_run`, посчитанный циклом выше.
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

    // Сколько тел получили проп в руку — единственный видимый без кадра след; считается по ПРИНЯТЫМ телам: тело, чей пул клипов не разрешился после пропа, пропущено целиком и не считается.
    let held_drawn = characters
        .iter()
        .filter(|character| character.held_kind.is_some())
        .count();

    // В порядке `WeaponClass::ALL` (колонки поставки), потому что `WeaponClass: Ord` следует ему.
    let classes: Vec<String> = class_counts
        .iter()
        .map(|(class, count)| format!("{class:?}={count}"))
        .collect();
    let summary = format!(
        "{} bodies ({} kinds), {held_drawn} armed, {tech_drawn} tech drawn, \
         {tech_skipped} tech skipped, {trader_skipped} traders skipped, \
         {people_skipped} people skipped, squad={} ({squad_landed} landed), classes[{}]",
        characters.len(),
        kinds.len(),
        squad.len(),
        classes.join(" "),
    );
    PopulationAssembly {
        kinds,
        characters,
        summary,
        squad,
        squad_member_bodies,
        preassigned,
        placements,
        drawn,
        unit_inv,
        stance_pools,
        item_tables,
        item_sets,
        level_thresholds,
        prop_kinds,
        alignment: alignment_graph,
        panic_table,
        trader_stock,
        entities,
        clip_caches,
    }
}
