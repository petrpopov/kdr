//! Загрузка уровня: заселение (`load_population`), сидячие места, таблицы ИИ и фракций.

use crate::level::scene::*;

/// Result of [`load_population`]: every distinct skin+material set the level's population needs,
/// every placed body, a one-line human summary for the load report, and the squad this load ends
/// up with (see [`GameScene`]'s own `squad` field doc for how that is decided).
pub(in crate::level::scene) struct PopulationAssembly {
    pub(in crate::level::scene) kinds: Vec<CharacterKindInput>,
    pub(in crate::level::scene) characters: Vec<PlacedCharacterInstance>,
    pub(in crate::level::scene) summary: String,
    pub(in crate::level::scene) squad: Squad,
    /// **`R8`: по одному индексу прохода на члена [`Self::squad`]** — где тело этого бойца
    /// лежит в списке тел, который садит [`seat_bodies`]. Пустой список значит «привязку не
    /// трогать» (деградировавшая загрузка: конструктор оставит [`SquadMember::body`] как есть).
    pub(in crate::level::scene) squad_member_bodies: Vec<Option<usize>>,
    /// **`R8`: номера, которые тела отряда УЖЕ носят в живом реестре** — ключ: индекс прохода,
    /// значение: номер слота. [`seat_bodies`] по нему ОБНОВЛЯЕТ существующую запись вместо
    /// добавления новой — номер сущности переживает карту (`[ДИЗ 0x5107C0]`, там же разбор).
    pub(in crate::level::scene) preassigned: BTreeMap<usize, usize>,
    /// Every body this load placed, reduced to `hex`/`team`/`section` -- see
    /// [`GameScene::bodies`]'s own doc for why this is a slim projection of the
    /// whole placement list rather than a single pre-picked `Option<usize>` anchor.
    pub(in crate::level::scene) placements: Vec<PopulationPlacement>,
    /// Кеш клипов этого прохода — сцена продлевает им свой
    /// ([`GameScene::clip_caches`]), чтобы смена оружейного класса на живой карте
    /// (`GameScene::reread_weapon_class`) переразрешала пулы из разобранного при загрузке,
    /// а не перечитывала `.SKEL` с диска.
    pub(in crate::level::scene) clip_caches: ClipCaches,
    /// ⛔ **Живой дефект 2026-08-16: `placements` и `characters` — РАЗНЫЕ нумерации.** Для каждого
    /// индекса из [`Self::placements`] здесь лежит его индекс в [`Self::characters`] (или `None`,
    /// если тело не рисуется вовсе). Заполняется тем же циклом, что кладёт тело в `characters`.
    ///
    /// Измерение, ради которого поле заведено (`h_house` → `china_town`, конец хода):
    /// `placements=71`, `characters=68` — три торговца (`toru`, `samlee`, `doshi`, индексы
    /// `67..69`) не рисуются вовсе, а пришедший отрядный боец стоит в `placements[70]` и в
    /// `characters[67]`. Пуш `set_character_transform_override(70, …)` уходил в пустоту: игрок
    /// ходил логически, фигурка стояла. На `h_house` (`placements=31`, `characters=31`, ноль
    /// торговцев) перекоса нет, поэтому баг вылезал только ПОСЛЕ перехода.
    ///
    /// ⚠️ Числа замера — в нумерации ДО `R4a1` (индексы списка расстановки). Само поле по-прежнему
    /// параллельно [`Self::placements`]: это продукт ОДНОГО прохода, и номера сущностей ему
    /// раздаёт уже [`seat_bodies`].
    pub(in crate::level::scene) drawn: Vec<Option<usize>>,
    /// The `Scripts/pol/unit_inv.txt` constants this load read, handed back so
    /// [`GameScene::set_gait`] can REPRICE a body's hex (`sub_583730`) without re-reading the file
    /// or keeping the whole table set alive. `None` under exactly the condition every placement's
    /// `movement` is `None` for: the file itself failed to load.
    ///
    /// A `Copy` struct of eleven `f32`s ([`crate::logic::unit_inv::UnitInv`]) -- cheap enough to
    /// hand up by value, which is why this is a scene-level field rather than a per-placement copy.
    pub(in crate::level::scene) unit_inv: Option<unit_inv::UnitInv>,
    /// Both stance blocks' resolved clip pools per placed body, parallel to `placements` --
    /// `None` for every body no species backs (a vehicle, a trader, a failed skin). This is what
    /// [`GameScene::set_stance`] hands the renderer when a body crouches or stands up
    /// (`sub_449800`); see [`BodyPools`]'s own doc.
    pub(in crate::level::scene) stance_pools: Vec<Option<BodyPools>>,
    /// The item tables this load read, handed up so the SCENE can own them. A carried item
    /// keeps a `sys_name` (`crate::logic::carried`), and resolving one back to a record needs the
    /// tables alive for the whole level -- they used to die with this function.
    pub(in crate::level::scene) item_tables: ItemTables,
    /// `item_sets.txt` этого захода, поднятый в сцену рядом с
    /// [`Self::item_tables`]: хранилище контейнера резолвится через него уже ПОСЛЕ загрузки
    /// (см. [`Self::use_object_at_cursor`]), и скан носительства bring-квеста разрешает
    /// имя набора живьём (`crate::logic::bring::resolve_set_checks`).
    pub(in crate::level::scene) item_sets: ItemSets,
    /// Пороги уровней этого захода (`Scripts/Logic/levelups.txt`), с которыми
    /// созданы все компоненты опыта расстановки; сцена держит их для последующих начислений.
    pub(in crate::level::scene) level_thresholds: crate::logic::experience::LevelThresholds,
    /// Every `hold_model` this load resolved to a drawn kind, keyed by the lowercased
    /// logical `.SKIN` path -- see [`GameScene::prop_kinds`], which owns it afterwards.
    ///
    /// Level-wide rather than per body because that is what it is: two bodies carrying the same gun
    /// share ONE kind (`resolve_character_kind`'s dedup cache), so a per-body copy stored the same
    /// pair seventy times over and still could not answer for an item that moved.
    pub(in crate::level::scene) prop_kinds: BTreeMap<String, usize>,
    /// `alignment.txt`, handed up for the same reason: the AI asks it every frame of every
    /// computer turn ([`GameScene::alignment`]).
    pub(in crate::level::scene) alignment: alignment::Alignment,
    /// `panic.txt`, likewise ([`GameScene::panic_table`]).
    pub(in crate::level::scene) panic_table: panic::PanicTable,
    /// M8/B3-3: what each seated trader has for sale -- [`crate::logic::trade::assortment`]'s roll,
    /// already computed by [`populate_into_with_difficulty`] and, before this field existed,
    /// discarded the moment this function returned. Keyed into [`Self::placements`]' own indices --
    /// see [`load_population`]'s own doc for why that needs re-keying whenever a carried-in squad
    /// filters/reorders the population it was rolled against.
    pub(in crate::level::scene) trader_stock: BTreeMap<usize, Vec<carried::Carried>>,
    /// `R3`: общий список сущностей этой загрузки — по записи на каждое тело из
    /// [`Self::placements`], нагрузка записи есть индекс тела в нём.
    ///
    /// Собран в порядке итогового списка (сначала приехавший отряд, потом население), потому что
    /// у движка к моменту прохода расстановки отряд в реестре уже лежит — см. блок `R3` в
    /// [`load_population`]. Хозяином состояния тело пока остаётся в `placements`; переселение —
    /// задача `R4`.
    pub(in crate::level::scene) entities: registry::Registry<usize>,
}

/// `Scripts/Spawn/ai.txt` -- outside `Scripts/Logic/`, like the spawn tables it keys off.
pub(in crate::level::scene) const AI_TABLE_LOGICAL_PATH: &str = "Scripts/Spawn/ai.txt";

/// The faction graph.
pub(in crate::level::scene) const ALIGNMENT_LOGICAL_PATH: &str = "Scripts/Logic/alignment.txt";

/// The morale-to-panic-state distribution.
pub(in crate::level::scene) const PANIC_LOGICAL_PATH: &str = "Scripts/Logic/panic.txt";

/// Read one shipped table through the asset overlays, or diagnose why not.
///
/// The three M7 tables have no loader of their own: each module parses BYTES, deliberately, so that
/// its tests never touch a disk. This is the one place that turns a logical path into bytes for
/// them, and a missing file is a diagnostic rather than a failed level -- the same rule every other
/// optional table in `load_population` follows.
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

/// Upper bound for a per-body clip-RNG seed draw ([`Lehmer::next_below`]) -- comfortably under the
/// generator's own domain (`crate::logic::rng`'s private modulus, `2^31 - 2`), so the draw can
/// never reach `next_below`'s rejection loop pathologically. [`Lehmer::new`] folds any `u32` seed
/// into its valid range regardless, so this only needs to spread seeds widely, not cover the full
/// `u32` space.
pub(in crate::level::scene) const SEED_DRAW_RANGE: u32 = 1_000_000_000;

/// Every MOVE checkbox of the hidden-movement mask, lit.
///
/// Not the default (see [`GameScene::hidden_movement_checkboxes`]) -- this is what a caller passes
/// to [`GameScene::debug_set_hidden_movement`] to WATCH the AI move instead of having its turn play
/// out at once.
#[allow(dead_code)]
/// See [`GameScene::hidden_movement_checkboxes`] for why this port picks a default at all and why
/// it picks this one. The SHOOT bits are deliberately absent: the matcher never reads one
/// (`crate::logic::hidden_movement`'s own doc -- that is the shipped defect, not an omission here).
pub(in crate::level::scene) const ALL_MOVES_SHOWN: u32 = hidden_movement::ENEMY_MOVE
    | hidden_movement::FRIEND_MOVE
    | hidden_movement::NEUTRAL_MOVE
    | hidden_movement::CIVILIAN_VEHICLE_MOVE
    | hidden_movement::CIVILIAN_HUMAN_MOVE;

/// The three data-driven terms a shot's formula reads, resolved off the shooter's own records.
///
/// `sub_527930` reads all three itself -- the cone angle out of `WeaponInfo+0x98` (`0x527985
/// movss xmm0,[eax+0x98]`, the loader fills it from the `max_scatter` column, default `10.0f`),
/// the accuracy falloff out of the cartridge's `falloff_level` (`ammo+0x7C`, loader
/// `sub_53DE10`), and the damage falloff is the ammunition's additional-damage type code
/// travelling through manager+52 / bullet+52 into `sub_584750`'s coefficient. The full chains
/// and the shipped value ranges are in
/// `docs/superpowers/specs/2026-09-05-kdr80-shot-damage-full-tract.md` §2.
pub(in crate::level::scene) struct ShotFormula {
    pub(in crate::level::scene) cone_angle_degrees: f32,
    pub(in crate::level::scene) accuracy_falloff: f32,
}

/// Resolves [`ShotFormula`] off the weapon and the loaded cartridge.
///
/// Without a cartridge the original never reaches the formula (`sub_528330` refuses an empty
/// magazine), so the neutral pair (1.0 accuracy falloff, 0.0 damage falloff) only keeps the
/// formula meaningful; the cone still comes off the weapon, exactly like the original.
pub(in crate::level::scene) fn shot_formula(
    weapon: &crate::logic::items::WeaponInfo,
    ammo: Option<&crate::logic::items::AmmoInfo>,
) -> ShotFormula {
    ShotFormula {
        cone_angle_degrees: attack::cone_angle_degrees(weapon),
        accuracy_falloff: attack::accuracy_falloff(ammo),
    }
}

/// ⛔ **Больше НЕ используется игрой** — оставлено только для проверок, которым нужен известный
/// поток на конкретной карте (`Lehmer::new(level_population_seed("h_house"))`).
///
/// Это была выдумка порта: зерно из хеша имени уровня, чтобы раскладка повторялась от запуска к
/// запуску. Разведка 2026-08-21 сняла посев движка целиком — целочисленный поток сеется
/// `time64(NULL)` в таблице статической инициализации (`crate::logic::rng`'s module doc), — и
/// живая игра теперь заводит генератор [`Lehmer::at_wall_clock`], один на весь запуск.
#[cfg_attr(not(test), allow(dead_code))]
pub(in crate::level::scene) fn level_population_seed(level_name: &str) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in level_name.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

/// Resolves the level's whole population: every body `crate::logic::spawn_runtime::populate`
/// places, turned into drawable [`PlacedCharacterInstance`]s against deduplicated
/// [`CharacterKindInput`]s.
///
/// **ONE spawn pass, with the campaign `phase`** (`0` when no `-phase` override was given). The
/// original's level loader reaches the spawner through vtable slot 11, `sub_54DD60`, which calls
/// `sub_549BC0(builder, rules, zoneMap, dword_70FD68)` a single time with the campaign-phase global
/// ([ПСК] `sub_54DD60`; [ДАН] the spawner singleton `dword_70FD74` is called on slot 11 from
/// `sub_50C4C0:215` and from nowhere else in the corpus). The pass draws from a per-level
/// [`Lehmer`] stream ([`level_population_seed`]) and fills the [`Occupancy`]
/// `crate::logic::squad::land` has ALREADY drawn from — the carried squad lands BEFORE this pass
/// runs (see the `[ДИЗ]` block at the landing itself: `0x54E267` against `0x54E294`) — so the
/// result is deterministic per level+phase.
///
/// **A second pass with `phase == -1` used to run in front of it, and that was the bug** behind the
/// owner's `h_house` showing 21 enemies instead of 7. `-1` is not a level-load sentinel: it is the
/// literal slot 12 (`sub_54B490`, i.e. `PoL::SpawnAct` = the script action `spawnz(X)`) hardcodes,
/// and in `sub_54AA10` it selects rows whose `phase` column is EMPTY and only those
/// ([`crate::logic::spawn_runtime::phase_matches`]' own doc quotes the disassembly). "Phase N" and
/// "empty phase" are disjoint sets covering the whole table, so running both passes placed the
/// ENTIRE table: `7 + 14 = 21` on `h_house`, `118` extra bodies (100 of them hostile) corpus-wide.
/// Rows with an empty phase are the ones only a script may place; until `PoL::SpawnAct` exists in
/// this port they simply do not appear, which is what a stock map looks like before its scene runs.
///
/// [`Section::People`] and [`Section::Vehicles`] bodies are both drawn, by the same skinned-mesh
/// path -- a car, drone or gate is a full skinned model with a seven-action clip set in the
/// original too, only joined through `Scripts/species/vehicle.txt` instead of a `people.txt`
/// `animations` column ([`resolve_vehicle_body`]). Only [`Section::Traders`] is skipped outright
/// (no skin/species data exists for a trader identity, `spawn_runtime`'s own module doc). A body
/// of either drawn section whose skin/species/clip chain does not resolve is skipped and
/// diagnosed, never fails the level; the counts land in [`PopulationAssembly::summary`].
///
/// The weapon class comes off the body's LIVE inventory ([`GameScene::active_held_item`],
/// the one answer `sub_548020` feeds both its halves), not off the spawn columns -- a squad member
/// recruited on another map arrives with `SquadMember::items` empty while his live record (R8)
/// carries the weapon, and the column has to follow the weapon, not the columns. A body's facing
/// (`PlacedCharacterInstance::facing_degrees`) is
/// [`crate::logic::spawn_runtime::PlacedCharacter::facing_degrees`] copied verbatim. **This file
/// performs no facing conversion of its own any more.** The clock hour became a stored angle where
/// the original converts it, inside the `direction` tokenizer
/// (`crate::logic::spawn_runtime::parse_direction_arcs`, `sub_54A140`'s disassembled
/// `-(h + 6) * 30`); converting here instead is what let a squad member's "no direction data"
/// sentinel be re-read as twelve o'clock, see `docs/bugs/2026-08-04-walking-sideways.md`.
///
/// # Squad carry-over (M4's last piece)
///
/// `incoming` is `Some` on every load [`GameScene::go_through_exit`] performs, `None` everywhere
/// else (see [`GameScene`]'s own `squad` field doc). When it is `Some`:
///
/// * this level's OWN `team == "player"` spawn-table rows are dropped from the ordinary population
///   ([`Squad::is_member`]) -- rendering them too would duplicate the carried squad on screen, the
///   task brief's own "no duplicates" requirement;
/// * the carried squad is placed on the destination's crossing hexes instead
///   ([`crate::logic::squad::land`]) — **BEFORE** the ordinary spawn pass runs, out of the same
///   [`Occupancy`] that pass then fills, so the arrivals take the crossing patch and the map's own
///   population settles around them. `[ДИЗ]` `sub_54DD60`: `0x54E267` puts event 1
///   (`UsualLevelEnter`, the handler `sub_5107C0` that only RE-SEATS existing squad bodies) on the
///   bus, and only `0x54E294` calls the population pass `sub_549BC0`. The landed bodies are then
///   folded into the SAME per-body kind/clip resolution loop below, rather than a second one, and
///   they come FIRST in the resulting list because in the original they already existed when
///   `0x54E294` ran;
/// * [`PopulationAssembly::squad`] is the SAME [`Squad`] handed in, unchanged.
///
/// When `incoming` is `None`, nothing about the ordinary population changes at all --
/// `team == "player"` rows render exactly as any other spawn-table row always has -- and
/// [`PopulationAssembly::squad`] is FORMED from them ([`Squad::form`]) so a later transition out of
/// THIS level has a squad to carry.
///
/// # `-give`
///
/// ⚠️ Порт-онли отладочный шов: у флага нет оригинала, kdgame.exe ничего подобного не делает
/// (см. [`crate::core::cli::LaunchOptions::give`]). Ниже описано поведение ПОРТА, не движка.
///
/// `give` is [`DebugOptions::give`]'s value, resolved once against [`ItemTables`] up front
/// ([`hold::resolve_holdable`] — NOT `hold::resolve`, whose table order hands `fiery_grenade`
/// back as a CARTRIDGE; that function's own doc has the trap) rather than per body. Every body
/// whose OWN `hands` resolution
/// ([`hold::held_item`]) is `Some` gets this resolved item substituted in instead, right before
/// it picks the species-matrix column and the prop `.SKIN` off it -- so both halves of
/// `sub_548020`'s split (`hold`'s own module doc) see the substitute, exactly as if the spawn
/// table had named it. A body whose `hands` resolves to `None` (empty-handed, or a name neither
/// `item_sets.txt` nor the item tables carry) is left alone. `give` naming something that does
/// not resolve at all is diagnosed once here, up front, and then behaves exactly like `give ==
/// None` — nobody's weapon changes.
///
/// # Подмена доходит и до ИНВЕНТАРЯ, не только до модели в руках
///
/// ⛔ Правка 2026-08-13, дефект нашёл живой тест: `-give fiery_grenade` печатал
/// `body 0 holds no grenade` на бросок. Подмена меняла ТОЛЬКО [`hold::HeldItem`] — колонку
/// матрицы видов и проп `.SKIN`, — а весь боевой слой читает не её, а
/// [`PopulationPlacement::inventory`]: и выстрел, и бросок спрашивают активный предмет
/// ([`GameScene::active_item_slot`]), который при опущенном флаге быстрого доступа и есть карман
/// [`crate::logic::death::Group::Hands`]. Тело держало гранату на экране и не имело её в руках по
/// данным.
///
/// Поэтому у тех же тел (условие ровно то же — `hands` резолвится в `Some`) карман
/// `Group::Hands` очищается ([`crate::logic::death::Inventory::drain_group`]) и в него кладётся
/// выданный предмет. Вид [`carried::Carried`] выводится из
/// [`crate::logic::items::ItemKind`], который вернул `hold::resolve`, а не
/// угадывается по имени — [`carried::Carried::from_kind`], там же и допущения этого вывода
/// (в частности: выданное оружие ПУСТОЕ, `ammo`/`rounds` остаются `None`). Имя, чей вид не
/// выводится (`equipment.txt` с `type = -`: ключи, кейсы), диагностируется один раз здесь же,
/// и тогда меняется только модель в руках — ровно то, что флаг умел до этой правки.
/// C4: everything a SCRIPTED spawn pass (`spawnz(X)`) needs that a level load does not.
///
/// Its presence is what turns [`load_population`] from spawner slot 11 (`sub_54DD60`, the level
/// load) into slot 12 (`sub_54B490`, what `PoL::SpawnAct::execute` calls). The two entries of the
/// original's spawner differ in exactly two things — the phase they select on and the rule list they
/// install — and so do these two paths; nothing else about building a body changes, which is the
/// whole reason this is a parameter rather than a second copy of the function.
pub(in crate::level::scene) struct ScriptedSpawn<'a> {
    /// The `sys_id` the act named. `SpawnOnlyWithSysId(X)` plus the literal phase `-1` are the whole
    /// rule set (`crate::logic::spawn_runtime::spawn_by_sys_id`).
    pub(in crate::level::scene) sys_id: &'a str,
    /// The LIVE occupancy of the running map ([`GameScene::live_occupancy`]) — a body seated by a
    /// script may not sit down on a hex somebody is already standing on.
    pub(in crate::level::scene) occupied: Occupancy,
}

/// Генератор больше не заводится внутри загрузки. У движка он ОДИН на весь процесс
/// (`crate::logic::rng`'s module doc), поэтому и здесь он приходит снаружи — от сцены, которая
/// несёт его через все загрузки уровня.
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
    // `R8`: живой реестр запуска, из которого снимаются ТЕЛА приехавшего отряда
    // ([`SquadMember::body`] — номера слота этого самого реестра; держатель —
    // [`super::entities`]). До `R8` тела возились клонами в `Incoming`, потому что реестр умирал
    // вместе со сценой.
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
    // a: `Scripts/pol/unit_inv.txt` -- its own file shape, outside `Scripts/Logic/`
    // (`logic::unit_inv`'s own module doc). Missing/unparseable is diagnosed the same way as the
    // tables above rather than failing the level; every placement's `movement` then reads `None`
    // (`PopulationPlacement::movement`'s own doc).
    let unit_inv = match unit_inv::load(assets) {
        Ok(load) => Some(load.inv),
        Err(error) => {
            diagnostics.insert(format!(
                "population: unit_inv.txt unreadable ({error}); movement points unavailable"
            ));
            None
        }
    };

    // The three tables the AI, the faction graph and panic read. Each is optional the
    // same way the tables above are: a level still loads without them, with every body factionless
    // (nobody's enemy, so no computer side ever attacks) and calm.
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

    // C4: a scripted pass brings the LIVE occupancy of the running map; a level load starts from
    // an empty set. See [`ScriptedSpawn`] for why. Генератор в обоих случаях ОДИН — тот, что
    // передал вызывающий, как у движка на весь процесс.
    let (scripted_sys_id, scripted_occupancy) = match scripted {
        Some(pass) => (Some(pass.sys_id), Some(pass.occupied)),
        None => (None, None),
    };
    // ONE `Occupancy` for the whole load: the carried squad's landing below claims out of it
    // first, the single spawn pass then fills what is left out of the SAME set, so neither side can
    // sit down on a hex the other already took. It used to be shared across TWO spawn passes as
    // well; see this function's own doc for why the second pass is gone.
    let mut occupied = scripted_occupancy.unwrap_or_else(|| Occupancy::new(grid.hexes.len()));
    // `sub_549F10` reads `game.type` and hands it to `sub_50D980`, which scales every spawn
    // record's `quantity` BEFORE anybody is placed. Read here rather than defaulted inside
    // `spawn_runtime` so the options screen's difficulty combo actually reaches the level; no
    // shipped `system.cfg` carries the key, so on stock data this resolves to the same
    // `DEFAULT_GAME_TYPE` (2 = Hard) the original registers.
    //
    // A3: `SystemConfig::int` (not `get_int().unwrap_or(...)`) is what falls through to
    // `sub_4908A0`'s registered default -- the same `2` `DEFAULT_GAME_TYPE` names, now read from the
    // ONE place that owns it. `system_config` is this function's own PARAMETER, not a fresh disk
    // read -- see [`GameScene::load_from_bytes_with_trace_and_phase_and_incoming`]'s doc for why
    // this crate no longer calls `SystemConfig::load` mid-level-load.
    let difficulty = Difficulty::from_config_int(system_config.int("game.type"));
    // A3 ≙ `game.anispeed` (`0x441FE4`): every root-motion speed measured below is `clip length /
    // anispeed`, so it must be the SAME number `GameScene::anispeed` gives the renderer. Read here
    // rather than passed in because this function already owns the level's config read.
    let anispeed = system_config.float("game.anispeed");
    // **U4: приехавший отряд занимает свои клетки ДО прохода расстановки.**
    //
    // `[ДИЗ]` `sub_54DD60`, тот самый проход расстановки уровня (слот 11):
    //
    // ```asm
    // 0x0054e242  push 4                       ; событие 4 — размеры полосы загрузки
    // 0x0054e25b  call 0x50f660                ; разослать по шине
    // 0x0054e267  push 1                       ; событие 1 — UsualLevelEnter, ПЕРЕСАДКА ОТРЯДА
    // 0x0054e274  call 0x50f660                ; разослать по шине
    // 0x0054e294  call 0x549bc0                ; и ТОЛЬКО ТЕПЕРЬ расстановка населения
    // 0x0054e29b  push 5                       ; событие 5
    // ```
    //
    // Адреса выше — от `sub_54DD60` и говорят только про ПОРЯДОК двух рассылок. Утверждение о том,
    // что делает обработчик события 1, — про другую функцию, и у него свой адрес:
    //
    // `[ДИЗ 0x5107C0…0x510A1E]` обработчик события 1 (`UsualLevelEnter`, слот 1): ни одного
    // создания сущности — бойцов высаживают из техники, удаляют роботов и чужих, каждому
    // оставшемуся выбирают клетку и угол и ставят на сетку. Разбор —
    // `docs/audit/recon-level-load-tree.md`, строка `0x5107C0`.
    //
    // `[ВЫВ]` ⇒ у оригинала клетки точки входа достаются отряду первыми, а население карты
    // садится вокруг него. До 2026-08-22 порт делал наоборот — расстановка, потом отряд в
    // остатки, — и приехавшему бойцу доставалась клетка, которую обычное тело не захотело.
    // Единственное, что здесь меняется, — ПОРЯДОК: набор занятых клеток тот же самый (`occupied`),
    // генератор тот же самый (на момент `U4`: задача `U5` заведёт генератор внутрь `squad::land`,
    // и тогда посадка, идущая первой, начнёт сдвигать поток жребиев расстановки),
    // `squad::land` вызывается с теми же аргументами, что и раньше.
    //
    // `[ВЫВ]` **И порядок тел в итоговом списке — оттуда же.** У оригинала тела отряда СУЩЕСТВУЮТ
    // к моменту `0x54E294` (их только размещают), а тела населения этот вызов ещё не создал, —
    // значит в общем списке живых приехавшие идут раньше созданных расстановкой. Поэтому
    // `placed_bodies` ниже начинается с `landed`, а не кончается им.
    //
    // ⚠️ Это именно `[ВЫВ]`, а не `[ДИЗ]`: **порядок обхода живых тел у движка не замерян.** Из
    // дизассемблера снят только порядок ДВУХ вызовов (`0x54E267` раньше `0x54E294`); что список
    // живых тел устроен как «кто раньше создан, тот раньше в списке» — рассуждение порта, прямого
    // замера под него нет. Расходиться это может ровно там, где порядок номеров тел на что-то
    // влияет; сегодня такое место одно — ключи `trader_stock` ниже, и они пересчитываются
    // (`a_traders_stock_still_belongs_to_the_trader_when_a_squad_arrives`).
    let landed: Vec<PlacedCharacter> = match incoming {
        Some(value) => {
            let landing_hexes = value
                .landing_point
                .map(|point| CrossingPoints::from_grid(grid).hexes(point).to_vec())
                .unwrap_or_default();
            // ⛔ `land` умеет сесть и без участка входа, но три причины пустого участка у неё
            // неразличимы, а одна из трёх — ПОЛОМКА. Разделить их может только вызывающий: у него
            // на руках и `landing_point`, и `diagnostics`.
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
            // U5: генератор ТОТ ЖЕ, что уйдёт в расстановку ниже. С 2026-08-22 `land` берёт из
            // него клетку и угол каждому приехавшему бойцу (`[ДИЗ 0x51096F…0x5109F6]`, разбор — в
            // доке `squad::land`), поэтому посадка, идущая первой, сдвигает поток жребиев
            // расстановки — как у оригинала, где оба обработчика тянут из одной пары `.data`.
            let landed = squad::land(&value.squad, grid, &landing_hexes, &mut occupied, rng);
            // ⛔ `land` обрывается, когда свободных клеток не осталось на ВСЕЙ сетке, и остаток
            // отряда не приезжает (её собственный док, раздел «Что здесь — решение ПОРТА»). На
            // шипнутых данных недостижимо, но если случится — потерянные обязаны быть НАЗВАНЫ, а
            // не раствориться в сводке.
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
    // `R9` (`sub_50BC40`): реестр уровня начинается ДО прохода расстановки — отряд в нём
    // лежит первым, и конструктор `DoNotSpawnTeammateRule` снимает имена с ЭТОГО обхода:
    // `begin(0x100, 4, 0x3B0000)` по реестру НА МОМЕНТ ЗАГРУЗКИ. Прежняя редакция брала имена
    // списком из `landed`; содержимое на шипнутых данных то же (записи `0..squad_landed` — это
    // и есть приехавший отряд), но узел обязан быть «строка → маска».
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
    // U7: событие 4 «сколько всего» — `[ДИЗ sub_510530]`. Знаменатель =
    // «сколько уже живёт» (счёт пришёл от вызывающего, снят ДО сноса) + «сколько ещё
    // создадут» — сумма колонки `quantity` строк секции, прошедших фазовый фильтр
    // ([ДИЗ sub_548490]: people/traders/vehicles, БЕЗ сложности и БЕЗ свободных клеток);
    // суммирование машинное, с заворотом, по строке за раз — как `v3 += v11` оригинала.
    // Само событие полосу НЕ двигает и текста не несёт — только шаг.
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
    // THE spawn pass of a level load -- one call, with the campaign phase, and nothing else.
    // `sub_54DD60` (vtable slot 11, the entry the level loader `sub_50C4C0:215` takes) reaches
    // `sub_549BC0(builder, rules, zoneMap, dword_70FD68)` exactly once, handing it the campaign
    // phase global rather than any sentinel -- [ПСК] `sub_54DD60`, and [ДАН] a corpus-wide grep of
    // the spawner singleton `dword_70FD74` finds slot 11 called from that one site and nowhere
    // else. A second `-1` pass used to run in front of this one; see this function's own doc.
    // C4:...or spawner slot 12 (`sub_54B490`) instead, when a `spawnz(X)` asked. Same table, same
    // grid, same seating loop — a different PHASE (the literal `-1`, i.e. "the rows only a script may
    // place") and a different rule list (`SpawnOnlyWithSysId`). Neither the difficulty scale nor any
    // "killed earlier" veto is installed on that path, and that is the original's own shape rather
    // than an omission here (`crate::logic::spawn_runtime::spawn_by_sys_id`'s own doc).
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
            // `R9` (`sub_50BC40`, `DoNotSpawnTeammateRule`): имена — ОБХОДОМ РЕЕСТРА, как у
            // оригинала. `[ДИЗ 0x50C4C0:127]` — `sub_50BC40(rule, 256, 4)`, а конструктор правила
            // (`[ПСК 0x50BC40]`, подтверждён чтением) идёт `begin(256, 4, 0x3B0000)` по реестру
            // НА МОМЕНТ ЗАГРУЗКИ и складывает имена найденных. Реестр уровня заведён ВЫШЕ
            // (отряд регистрируется первым — `[ДИЗ 0x5107C0]`), так что здесь по нему можно
            // пройтись той же тройкой.
            &teammates,
            // Счётчики убитых и поимённые вета — тот же синглтон, что читает и
            // ДОПОЛНЯЕТ этот проход (Count — find-or-create, `[ДИЗ 0x579199]`).
            kills,
        ),
    };
    for problem in &this_phase.problems {
        diagnostics.insert(format!("population: {problem}"));
    }
    // M8/B3-3: `trader_stock` is keyed by the seated body's index in the SAME list `all_placed`
    // becomes, which with a single spawn pass is that pass's own indexing verbatim -- the offset
    // re-keying this used to need existed only to splice a second pass's indices onto the first's.
    //
    // **Ролл разворачивается в ОТДЕЛЬНЫЕ ЭКЗЕМПЛЯРЫ ещё здесь.**
    // `TraderThingFactory` (внутренний `do/while` `sub_548730`) у оригинала создаёт `count`
    // отдельных `Thing`; до этой правки полка носила `StockEntry { sys_name, count }`, и
    // проданное терялось (D22). Заводское заполнение одного экземпляра — `carried_for_stock`
    // (пустой ствол, полная обойма: док [`crate::logic::trade::assortment`]); предмет, чьего
    // имени нет в таблицах, не создаётся — у оригинала нет объекта без `ThingInfo`.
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
            // Строки «своих» из таблицы уровня выбрасываются как и раньше: эти тела уже
            // приехали, рисовать их вторым экземпляром нельзя.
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
        // Фраза «приехавший боец никогда не торговец» до этой строки ничем не подпиралась: у тела,
        // выброшенного фильтром выше, товар исчезал бы молча.
        debug_assert!(
            trader_stock_all.is_empty(),
            "товар остался у тела, выброшенного фильтром: {:?}",
            trader_stock_all.keys().collect::<Vec<_>>()
        );
        (bodies, stock_by_body, renumbered)
    } else {
        // Ни одного тела не выброшено и ни одного не добавлено в голову списка, значит номера
        // прохода расстановки и есть номера итогового списка.
        let renumbered = (0..all_placed.len()).map(Some).collect();
        (all_placed, trader_stock_all, renumbered)
    };
    // R3: ОБЩИЙ СПИСОК СУЩНОСТЕЙ уровня — то, чего у порта не было вовсе.
    //
    // `[ДИЗ 0x516550]` у движка это один статический массив на 256 слотов (`0x70F648`), где
    // индекс слота ЕСТЬ номер сущности; тело попадает в него в момент создания
    // (`sub_516E90` — последний вызов каждой из трёх фабрик `EntityBuilder`), а к моменту
    // прохода расстановки приехавший отряд в нём уже лежит: заход на карту `sub_5107C0` не
    // пересоздаёт его записи, а лишь сносит чужие (`sub_50B960(0x700, 0xFFFFFFFB, 0x3B0000)`).
    // Поэтому и здесь отряд регистрируется ПЕРВЫМ, а население — после него и в порядке
    // итогового списка.
    //
    // Нагрузка записи — номер тела в `placed_bodies`, он же номер в `placements` ниже. Хозяином
    // состояния тело пока остаётся там: переселение тел внутрь реестра — задача `R4`.
    //
    // `R5b`: младший байт слова — СТОРОНА, и раздаёт её проход расстановки по колонке `team`
    // (`spawn_runtime::team_byte_for`, там же адреса трёх мест вызова слота 5 `EntityBuilder` и
    // таблица парсера `sub_549160`). Здесь слово берётся из реестра ПРОХОДА уже со своей стороной,
    // и дописывается ровно одно — `0x04` тем, кто на этой карте вступает в отряд.
    //
    // `[ДИЗ 0x5C6780..0x5C67D8]` **`0x04` ставится в момент ВСТУПЛЕНИЯ в отряд, а не при
    // создании тела и не по тому, откуда игрок пришёл на карту.** Приём в отряд:
    //
    // ```text
    // 0x5c678d  cmp esi, 4                 ; вступают в отряд игрока?
    // 0x5c6792  push 0x3b0000 / push esi / push 0x100
    // 0x5c67a1  call 0x516550 / 0x5c67a8 call 0x5205f0   ; begin(0x100, 4, 0x3B0000)
    // 0x5c67bd  cmp ecx,[eax+0xc] / 0x5c67c8 cmp ecx,[eax+0x10] ; отряд ещё пуст?
    // 0x5c67d8  call 0x5287f0              ; ВОТ ЗДЕСЬ телу переписывается младший байт
    // ```
    //
    // а сам `sub_5287F0` кончается `[ДИЗ 0x528A3C..0x528A50]`:
    //
    // ```text
    // 0x528a3e  call 0x516670   ; старый младший байт
    // 0x528a46  call 0x515a30   ; слово &= ~старый байт  -- младший байт обнулён
    // 0x528a50  call 0x518f80   ; слово |= новый байт
    // ```
    //
    // То есть тело СОЗДАЁТСЯ фабрикой со словом `вид | 0x10001` и получает `0x04` отдельным
    // вызовом, когда вступает в отряд. У порта момент вступления на СВОЕЙ карте — это
    // [`Squad::form`], и её фильтр (`section == People && team == "player"`) повторён здесь
    // дословно.
    //
    // `[ДАН]` подтверждение с другой стороны: заход на карту `sub_5107C0` зовёт
    // `sub_50B960(0x700, 0xFFFFFFFB, 0x3B0000)` — сносит всех, у кого в младшем байте есть бит,
    // отличный от `0x04`. Оставь порт стартовому отряду умолчание `0x01`, и этот снос вынес бы
    // его при первом же переходе: одно и то же тело не может нести разное слово в зависимости от
    // того, как игрок попал на карту.
    // `R9`: регистрация отряда ПОДНЯТА выше, к проходу расстановки (реестр обязан существовать
    // к моменту конструктора `DoNotSpawnTeammateRule`, как у оригинала, — см. блок у прохода).
    // Здесь продолжается начатое: слова вида берутся из реестра ПРОХОДА, а не выводятся заново
    // из секции: так у записи ровно один источник, и расхождение «в проходе одно, в уровне
    // другое» невозможно. Младший байт — единственное, что здесь дописывается, и ровно тем
    // телам, которые только что вступили в отряд.
    for (_, entry) in
        pass_entities.walk(registry::ANY_KIND, registry::ANY_TEAM, registry::ANY_PLACE)
    {
        let Some(index) = renumbered
            .get(*entry.payload())
            .copied()
            .expect("нагрузка записи прохода вне его собственного списка тел")
        else {
            // Тело выброшено фильтром «свой»: в итоговом списке его нет, значит и в реестре
            // уровня ему места нет.
            continue;
        };
        // На карте с приехавшим отрядом сюда не доходит ни одно «своё» тело — их все выбросил
        // фильтр выше, — так что ветка `0x04` работает ровно на стартовой карте.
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
    // Every body's `hex`/`team`/`section`, taken here -- before the loop below consumes
    // `placed_bodies` -- rather than tracked from `characters` as it fills: a body whose
    // skin/species/clip data fails to resolve still occupies a real hex and is still a fine
    // candidate for `GameScene::squad_anchor_hex` (or a future selection query), even though it
    // never becomes a drawn [`PlacedCharacterInstance`] (which itself carries neither `hex` nor
    // `team` at all -- `PlacedCharacterInstance`'s own doc).
    let mut placements: Vec<PopulationPlacement> = placed_bodies
        .iter()
        .map(|body| {
            // a: `None` whenever `unit_inv.txt` failed to load, OR (structurally, via
            // `character_movement`'s own `people.people.get` lookup) whenever `body.person` is a
            // `tech.txt`/trader name rather than a `people.txt` one -- see
            // `PopulationPlacement::movement`'s own doc.
            // M9: a `tech.txt` body gets its own snapshot -- move points straight out of the
            // table's `movepoints` column and `VehicleMoveStrategy`'s own hex price. Before this
            // every vehicle showed `mp -` in the roster and stood still for the whole battle,
            // because the human path above structurally cannot serve it.
            let movement = movepoints::vehicle_movement(&body.person, &people).or_else(|| {
                unit_inv.as_ref().and_then(|inv| {
                    movepoints::character_movement(
                        body,
                        &people,
                        &item_tables,
                        &item_sets,
                        inv,
                        // No live per-turn stance/gait state exists yet (M5.5b) -- the original's
                        // own resting default, per `PopulationPlacement::movement`'s own doc.
                        movepoints::Stance::SimpleStand,
                        movepoints::Gait::Walk,
                        // TODO: strength bonus from implants/traits -- not modeled in this
                        // port yet (`movepoints::turn_start_mp`'s own doc on why this stays a
                        // visible `0` at the call site rather than hardcoded inside the module).
                        0,
                    )
                })
            });
            // M11-fix: resolved HERE, before the struct literal, because two of its fields need it
            // -- `inventory` takes it whole, and `resistances` reads the worn equipment out of it.
            // The tables it is resolved against (`item_sets`, `item_tables`) do not outlive this
            // function, which is the same reason every other per-body snapshot in this struct is
            // taken at load.
            let inventory = carried::carry(&loadout::equip(&item_sets, &item_tables, body));
            // M11-fix: the SECOND summand of every resistance the original reads. Its three
            // resistance getters are each an addition of two fields (`sub_5166E0` shock,
            // `sub_516480` flame, `sub_516410` electric -- `crate::logic::implants`'s own module
            // doc quotes all three), and until this line the port passed only the first, so
            // `implants::Bonuses` was reachable from its own unit tests and from nowhere else.
            //
            // ⚠️ **Which pockets contribute is this port's reading, not a recovered fact.** The
            // writer of the original's bonus field was never located, so there is no evidence about
            // which slots feed it. `Group::Implants` is the pocket the shipped `implants` spawn
            // column fills (measured: `anna` on `club_out` carries `(+ auto_medikit antishocker
            // antishocker antishocker brain_accelarator)`, `oilrill` on `science` three
            // `thermoregulator`s), and `Group::Body` is included because an `item_sets.txt` script
            // may nest an `implant(...)` inside the same set the `body` column names, which
            // `loadout::equip` then files under `Group::Body`. Head, knees and backpack are NOT
            // read: a medikit in a knee pocket is carried, not worn. `Bonuses::from_worn` drops
            // everything whose `status` is not `always` on top of that.
            let worn = implants::Bonuses::from_worn(
                inventory
                    .iter_group(crate::logic::death::Group::Body)
                    .chain(inventory.iter_group(crate::logic::death::Group::Implants))
                    .filter_map(|(_slot, item)| item.equipment(&item_tables)),
            );
            PopulationPlacement {
                hex: body.hex,
                // M8 (A): `people.txt`'s own `view_bone` column, snapshotted here for the same
                // reason `tech_weapon`/`tech_hit_effect` are -- `PeopleTables` does not outlive
                // this function, and the view-from-a-soldier camera needs the name every frame.
                // A `tech.txt` row's column may be blank (`TechInfo::view_bone` is an `Option`),
                // and a blank name is exactly the original's "no bone, stay on the free camera":
                // `sub_4B7C10` refuses to attach when `sub_444E70(mesh, name)` finds nothing.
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
                // M11-fix: read off the SAME `tech.txt` row `tech_weapon` just read, because
                // `as_weapon` drops it on the floor -- `PopulationPlacement::tech_hit_effect`'s own
                // doc for why the field lives here and not on `WeaponInfo`. Not filtered by
                // `is_armed`: an unarmed row's cell is blank anyway (measured: all 47 of them), so
                // filtering would only add a branch that cannot change the answer.
                tech_hit_effect: people
                    .tech
                    .get(&body.person)
                    .map_or_else(String::new, |tech| tech.hit_effect.clone()),
                // §5.3/§5.4: три колонки смерти техники, снятые с той же строки
                // `tech.txt`, что и `tech_hit_effect` выше, по той же причине: таблицы закрываются.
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
                // M10: `tech.txt`'s `size` column, translated through the engine's own out-of-order
                // size codes -- `PopulationPlacement::footprint_rings`' own doc. A person is not in
                // `people.tech` at all and keeps `0`, which is what the original gives it too.
                footprint_rings: people
                    .tech
                    .get(&body.person)
                    .map_or(0, |tech| tech.size.occupied_rings()),
                // M9: where this body STARTED. `hex` moves as it walks; a civilian's
                // `CircleCheckPoints` draws around the cell it was placed on and nothing else
                // (`sub_5221F0` captures the position at construction, once).
                spawn_hex: body.hex,
                spawn_facing_degrees: body.facing_degrees,
                team: body.team.clone(),
                section: body.section,
                position: body.position,
                facing_degrees: body.facing_degrees,
                sys_name: body.person.clone(),
                record: body.record,
                // Столбцы `label`/`zone` той же строки расстановки — снимок при
                // загрузке (`PopulationPlacement::label`'s own doc).
                label: body.label.clone(),
                spawn_zone: body.zone.clone(),
                // Read here, from the tables this function still has open -- the use gate
                // needs it long after they are dropped. See `PopulationPlacement::wisdom`.
                wisdom: people
                    .people
                    .get(&body.person)
                    .map_or(0, |person| person.wisdom),
                // M8 block 8: the second summand of `sub_516C50`, off the same `worn` bonuses the
                // resistances below are built from -- `PopulationPlacement::wisdom_bonus`.
                wisdom_bonus: worn.wisdom,
                // Остальные каналы `A` оригинала — тот же одноразовый
                // пересчёт при построении тела, что `wisdom_bonus`/`resistances` выше. Это
                // СТАРТОВОЕ заполнение живых каналов: писатель установки (`sub_516F50` /
                // `sub_516CD0`, [`GameScene::click_inventory_slot`]) добавляет дельты поверх,
                // повторного прочтения инвентаря поверх живых каналов не бывает.
                accuracy_bonus: worn.accuracy,
                // Долг точности за бег (`H[68]`) при построении тела
                // всегда пуст — оригинал строит человека с нулевыми очередями восстановления.
                run_accuracy_debt: 0,
                strength_bonus: worn.strength,
                reaction_bonus: worn.reaction,
                regeneration: worn.health,
                sight_bonus: worn.sight as f32,
                // Свежее тело без применённой прокачки — блоки
                // A и B совпадают, восемь сумм [`Self::levelup`] пусты.
                levelup: [0; crate::logic::levelup::TRAIT_COUNT],
                // M8/B3-3: `people.txt`'s `rank` column -- see `PopulationPlacement::rank`'s own
                // doc for why this is read off whichever body is selected rather than off a
                // `"player"` entity this port does not have.
                rank: people
                    .people
                    .get(&body.person)
                    .map_or(0, |person| person.rank),
                // Вес «опасности» боевой темы — см. `danger_points`' own doc.
                // Человек и техника читают свою колонку; торговцу (нет ни в people, ни в
                // tech) достаётся 0.
                danger_points: if let Some(person) = people.people.get(&body.person) {
                    person.danger_points
                } else {
                    people
                        .tech
                        .get(&body.person)
                        .map_or(0, |tech| tech.danger_points)
                },
                // `R7`: колонка `type` — снимок по той же причине, что `sight`/`movement`:
                // таблицы закрываются, когда `load_population` возвращает управление, а
                // `recompute_alert_stances` спрашивает роль на каждом пересчёте.
                role: people.people.get(&body.person).map(|person| person.role),
                // V1c: см. `PopulationPlacement::cannot_dismiss`. Тело не из `people.txt`
                // (техника, торговец) остаётся `false`, то есть «выгнать можно» — и попадает в ту
                // же категорию, что герои. В отряд оно всё равно не вступает.
                cannot_dismiss: people
                    .people
                    .get(&body.person)
                    .is_some_and(|person| person.cannot_dismiss),
                // M8 block 8: the three `tech.txt` columns the hack reads. A person is not in
                // `people.tech` at all and keeps `false`/`0`/`0`, which is what the original's own
                // getters would find for one.
                is_robot: people
                    .tech
                    .get(&body.person)
                    .is_some_and(|tech| hack::is_robot(tech.kind)),
                // `N2.5`: та же колонка, второе её значение — `sub_517340`.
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
                // `N2`: две колонки носителя, снятые здесь по той же причине, что и три
                // предыдущие, — `прототип+0x5C` и `прототип+0x60`. Человек и торговец в
                // `people.tech` не лежат вовсе и остаются с нулями: посадить в них нельзя, потому
                // что вместимость обязана быть СТРОГО больше экипажа.
                carrier_capacity: people
                    .tech
                    .get(&body.person)
                    .map_or(0, |tech| tech.capacity),
                driver_skill_required: people.tech.get(&body.person).map_or(0, |tech| tech.drive),
                // опыт/уровень/очки/мораль — только людям, `Experience::at_spawn`
                // The live balance starts a fresh turn's worth (`PopulationPlacement::current_mp`'s
                // own doc), and is `None` for exactly the bodies `movement` itself is `None` for.
                current_mp: movement.as_ref().map(|movement| movement.turn_start_mp),
                // turn26: оба поля шагов начала хода (`PopulationPlacement::mp_correction`/
                // `periodic_damage`'s own docs) — писателя нет ни у оригинала (UNRESOLVED), ни
                // у порта, поэтому всегда 0 при загрузке; механизм в `begin_side_turn` спит.
                mp_correction: 0,
                periodic_damage: 0,
                movement,
                // Filled in below, once `class` (M4 phase A) is resolved for this body -- see the
                // `placements[placement_index].walk_speed = ...` write site further down (M5.5b,
                // M5.8). A body that never reaches that write site (a vehicle, a trader, or
                // one whose species/skin fails to resolve) keeps these: no measured speeds, no
                // resolved `Run` cells, and `can_run = false`, which is the correct answer for a
                // body this port has no gait system for at all rather than a placeholder.
                walk_speed: None,
                run_speed: None,
                crouch_walk_speed: None,
                crouch_run_speed: None,
                run_clips_by_stance: [0, 0],
                gait: movepoints::Gait::Walk,
                // How a freshly constructed `GraphHuman` behaves -- walk / stand / Simple
                // (`movepoints::Stance`'s doc: `sub_545720` writes 0/0/2, readers test `== 1`).
                stance: movepoints::Stance::SimpleStand,
                // `R7`: подрежим свежего `GraphHuman` -- литеральная `2` из `sub_545720`,
                // то есть «никого не вижу». Настоящее значение придёт последним шагом загрузки,
                // из `GameScene::recompute_alert_stances`.
                alert: false,
                // Read here, from the tables this function still has open, because
                // `can_crouch`/`can_run` both need it long after they are dropped
                // (`PopulationPlacement::wears_scuba`'s own doc). A vehicle/trader wears no armour
                // this port models, and `wears_scuba` on one is `false` for the same reason it is
                // on an unarmoured person: no `body` cell resolves to a scuba armour.
                wears_scuba: movepoints::wears_scuba(body, &item_tables, &item_sets),
                // The seven spawn columns become a live, slotted inventory here and nowhere
                // else -- this is the last place `PlacedCharacter::items` exists at all.
                inventory,
                // F5: the storage object the original builds here is zeroed, so its `+72` is `0`
                // (the hands are the item source) and its strategy has no cursor yet.
                fast_access: false,
                fast_access_slot: None,
                // Round 3: filled in below, in the same people loop that resolves this body's own
                // character kind -- the kind list does not exist yet at this point. A body that
                // never reaches that write site (a vehicle, a trader, a failed skin) keeps a `None`
                // prop, which is what it draws anyway.
                drawn_prop_kind: None,
                said_weapon_voices: 0,
                // `label` -> `ai.txt` -> `subteam`, и это ЕДИНСТВЕННЫЙ писатель
                // имени подкоманды — ≙ `[ПСК 0x5526E0:130..143, ДИЗ 0x5527D4/0x5527DC]`, где
                // контекст создаётся из колонки `subteam` файла `Scripts/Spawn/ai.txt`, а `none`
                // и пустая строка контекста НЕ создают, без ворот по стороне. Прежняя ветка
                // «стороне игрока — `"player"`» снята: это было изобретение порта;
                // у оригинала тело стороны 4 с `none` контекста не получает вовсе, а во
                // враждебности ключ стороны `4` — литерал `"player"` со стека `sub_5767A0`.
                // [ДАН] замер по всем `Scripts/Spawn/*.txt`: у всех восьми строк с `team=player`
                // (`h_house`, `cybercenter` ×3, `prison` ×3, `h_sandbox`) label `some_label` →
                // `ai.txt none`, так что на шипнутых данных наблюдаемого
                // следа у снятой ветки и не было.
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
                // M11: both start empty -- nobody has been shot at or told anything before the
                // first turn, which is also what the node's own zeroed fields mean.
                shot_at_from: None,
                reported_enemy_at: None,
                reported_enemy_reporter: None,
                // M12 (P1-12): no civilian has a route point until its node asks for one, and
                // nobody has been shot yet.
                civilian_point: None,
                civilian_hit: None,
                accuracy: match body.section {
                    Section::People => people
                        .people
                        .get(&body.person)
                        .map(|person| person.accuracy as f32),
                    Section::Vehicles | Section::Traders => None,
                },
                // п.24 аудита: записанные базы для пересчёта ран (`sub_526BE0` читает
                // запись, не канал) — снимок тем же местом, что и сами каналы.
                record_accuracy: people
                    .people
                    .get(&body.person)
                    .map_or(0, |person| person.accuracy),
                record_dexterity: people
                    .people
                    .get(&body.person)
                    .map_or(0, |person| person.dexterity),
                // M11-fix wave 3: the two throw stats, off the same row and the same section match
                // -- `PopulationPlacement::strength`'s own doc for what the original adds to
                // strength that this port cannot.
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
                // M11-fix: `people.txt` base PLUS the worn-equipment bonus, which is what all three
                // of the original's getters return (`worn`'s own comment above). No clamp, on
                // purpose: `damage::resisted` has none either, so a total past `100` turns the hit
                // into healing, and the implants are the only data path that can get a body there
                // (`implants`'s module doc; `oilrill` reaches `10 + 3*45 = 145` flame off the
                // shipped `science.txt` row).
                resistances: match body.section {
                    Section::People => {
                        let row = people.people.get(&body.person);
                        worn.resistances(
                            row.map_or(0, |person| person.shock_res),
                            row.map_or(0, |person| person.electric_res),
                            row.map_or(0, |person| person.flame_res),
                        )
                    }
                    // A vehicle/trader keeps no resistance columns in `tech.txt` at all (measured:
                    // no `*_res` header there) and this port models no worn equipment for one, so
                    // both summands are zero and the sum is `Resistances::default()`.
                    Section::Vehicles | Section::Traders => damage::Resistances::default(),
                },
                can_run: false,
                weapon_class: None,
                // Наполняется циклом разовых тел ниже — колонка известна только там, где
                // разрешаются и пулы.
                animations: String::new(),
                // Read straight off the SAME `people`/`tech` row `movement`/`character_movement`
                // just consulted above -- `Section::Traders` and an unresolved `sys_name` both fall
                // through to `None`, matching `crate::logic::vision::spectator_for`'s own cases.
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
                // Same section match as `sight` immediately above, off the same two tables'
                // `health` column (`PopulationPlacement::health`'s own doc) -- a freshly placed
                // body appears whole (`Health::full`).
                //
                // /баг28: секция `traders` больше НЕ «пула не имеет» — торговец получает
                // [`TRADER_HEALTH`] (решение порта; величины в данных движка нет, разбор — на
                // константе). Без пула все три пути урона отказывали торговцу молча: гейт фабрики
                // выстрела (`fire_between`), прилёт пули (`apply_bullet_arrival`) и фильтр жертв
                // взрыва (`detonate_grenade`) — Ctrl-огонь по торговцу не делал НИЧЕГО, граната
                // рядом ломала мебель мимо него.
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
                // опыт/уровень/очки/мораль — только людям, `Experience::at_spawn`
                // повторяет `sub_511DF0` + `[ДИЗ 0x511EF3..0x511F07]` (базовые уровни
                // `base_levelup`, нулевые очки, полная мораль).
                experience: match body.section {
                    Section::People => people.people.get(&body.person).map(|person| {
                        crate::logic::experience::Experience::at_spawn(person, &level_thresholds)
                    }),
                    Section::Vehicles | Section::Traders => None,
                },
                // Цена смерти — колонка `experience` человека либо
                // `expirience_for_kill` техники (`sub_50F7F0` берёт её слотом 5/7).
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
                // `fibre` и `levelup_rise` нужны только людям — штраф морали
                // (`sub_5274C0`) и очки за уровень (`sub_527530`).
                fibre: people
                    .people
                    .get(&body.person)
                    .map_or(0.0, |person| person.fibre),
                levelup_rise: people
                    .people
                    .get(&body.person)
                    .map_or(0, |person| person.levelup_rise),
                // M11-fix: the mode every body starts on -- `PopulationPlacement::fire_mode`'s own
                // doc for why it is a body field and not a scene one.
                fire_mode: accuracy::FireMode::Aimed,
                // M11-fix: a freshly placed body is whole, and `sub_526B50` resets all five slots
                // at full health anyway, so an unwounded body's penalty is zero by both routes.
                stat_penalties: crate::logic::treatment::StatPenalties::default(),
                // Ни одного шага сквозь огонь — счётчик `strategy[+88]` тела.
                fire_steps: 0,
                // M11-fix: alive.
                corpse: None,
                // C2: on the level. Only `disappear(X)` ever sets this.
                // The overlay, not the table -- see the `locale2` binding's own comment. `people`
                // first and `tech` second, matching every other row lookup in this literal; a
                // missing key yields an empty biography, which is what the original shows too
                // (`Locale2::field` has no fallback by design).
                //
                // Третьим — торговцы, по тем же [ДИЗ], что у `display_name` ниже:
                // traders-загрузчик `sub_57D900` кладёт «traders.»+sys+«.description» в те же
                // +28 записи вида ([ДИЗ] 0x57dad1: `push 0x694404` («traders.»), `push
                // 0x6905a4` (».description") → `operator=` на `[esi+0x1c]`).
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
                // E1: имя для строки реплики. Берётся из УЖЕ локализованных таблиц (`load`
                // зовёт `localize`), `people` первым и `tech` вторым — тот же порядок, что у
                // строки выше и у всякого другого поиска в этом литерале.
                //
                // Четвёртым — таблица торговцев. У оригинала запись вида одна на все
                // три вида тел (`EntityInfo`, строки на +4 sys_name / +16 имя / +28 описание,
                // `HumanInfo`/`TraderInfo` — её наследники [RTTI]), и КАЖДЫЙ загрузчик кладёт
                // локализованное имя в одни и те же +16: people-загрузчик `sub_5193A0`
                // ([ДИЗ] 0x519625: `call 0x5c31a0` (locale2::get «people.»+sys+«.name») →
                // `lea ecx,[ebx+0x10]` → `operator=`), tech-загрузчик `sub_51A610`, traders-
                // загрузчик `sub_57D900` ([ДИЗ] 0x57da97: locale2::get «traders.»+sys+«.name»
                // → `lea ecx,[esi+0x10]` → `operator=`). `sub_52B5B0` возвращает те же +16
                // (`return this+16`), и реплика всегда «имя + ": " + текст» ([ДИЗ]
                // 0x550FFD…0x55102A, разделитель 0x692BCC) — в том числе для тела секции
                // Traders. Пропуск traders-поиска давал пустое имя (« : текст») всем
                // говорящим торговцам: samlee, toru, doshi, toshi, tom, mila, chris, mary,
                // rob. Пересечений имён торговцев с people.txt/tech.txt нет (проверено по
                // 166+59 шипнутым строкам), поэтому хвост цепочки меняет ответ только им.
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

    // Поза (походка + стойка) приехавшего отряда — живой дефект 2026-08-16, три перехода
    // подряд: «перешёл на уровень — выключился бег». Всё, что дальше, восстанавливает `+44`/`+48`
    // на телах, которые порт СОБРАЛ ЗАНОВО (оригиналу восстанавливать нечего: `UsualLevelEnter`
    // слот 1, `sub_5107C0`, не конструирует сущностей вовсе — он размещает уже существующие,
    // `docs/audit/recon-gait-and-yes-no-keys.md` §2).
    //
    // Две оси разведены по времени, и порядок обязателен:
    //
    // * **стойка — здесь, ДО цикла резолва.** От неё зависят обе вещи, которые цикл вычисляет:
    //   вето `sub_514A70` читает клетку `Run` ТЕКУЩЕЙ стойки
    //   (`PopulationPlacement::run_clips_by_stance`), а рендеру нужен свой блок клипов (`Sit` или
    //   `SimpleStand`) уже в момент `characters.push`;
    // * **походка — ПОСЛЕ цикла** (см. второй кусок ниже), потому что её вето читает `can_run`,
    //   который цикл только что и посчитал.
    let carried_poses: Vec<(movepoints::Gait, movepoints::Stance)> = match incoming {
        Some(_) => squad
            .members
            .iter()
            .map(|member| (member.gait, member.stance))
            .collect(),
        // Свежая загрузка: отряд ФОРМИРУЕТСЯ здесь, восстанавливать нечего, и тела остаются на
        // дефолте конструктора (`sub_545720`: шаг / стоя).
        None => Vec::new(),
    };
    let squad_bodies: Vec<usize> = if carried_poses.is_empty() {
        Vec::new()
    } else {
        // Тот же фильтр, которым отряд отбирается на другом конце переезда
        // (`GameScene::squad_body_indices`, `Squad::form`): при живом `incoming` собственные
        // `team == "player"` строки карты уже выброшены выше, так что это ровно приземлившиеся тела
        // и ровно в порядке `Squad::members`.
        placements
            .iter()
            .enumerate()
            .filter(|(_, placement)| {
                placement.section == Section::People && placement.team == squad::PLAYER_TEAM
            })
            .map(|(index, _)| index)
            .collect()
    };
    // **Тело приехавшего бойца — ТО ЖЕ САМОЕ, а не собранное заново.**
    //
    // `[ДИЗ 0x5107C0]`: `UsualLevelEnter` сущностей не конструирует. Реестр — статический массив
    // на 256 слотов, один на весь запуск; заход сносит чужих двумя проходами
    // (`sub_50B960(0x700, ~4, 0x3B0000)` и `sub_50B960(~0x100, 0xFF, 0x3B0000)`), а оставшихся
    // ПЕРЕСТАВЛЯЕТ обходом `sub_5205F0(0x700, 0xFF, 0x3B0000)`: слот 8 сажает на точку входа,
    // слот 11 разворачивает на случайный угол. Ни здоровье, ни рюкзак, ни опыт при этом не
    // трогаются — их просто некому потерять.
    //
    // **`R8`: тело берётся ЖИВЫМ из реестра** — по номеру слота [`SquadMember::body`], тому
    // самому, что пережил переход в держателе ([`super::entities`]). До `R8` тело ВЕЗЛОСЬ клоном
    // в `Incoming::carried_bodies`, потому что реестр умирал вместе со сценой; груз упразднён.
    // Из НОВОЙ сборки телу достаётся ровно то, что принадлежит этой карте: место, строка таблицы
    // и кэш рендера; всё остальное живёт в записи и никуда не ездило.
    let carried_from_registry: Vec<Option<PopulationPlacement>> = match incoming {
        Some(value) => value
            .squad
            .members
            .iter()
            .map(|member| {
                member
                    .body
                    // ⛔ Номер, за которым в реестре пусто (тело погибло на прошлой карте), — не
                    // ошибка: такое место собирается из таблицы этой карты, как и прежде.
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
            // Место даёт эта карта: клетку и угол уже выбрала `squad::land` тем же жребием, каким
            // оригинал зовёт слоты 8 и 11.
            fresh.hex = hex;
            fresh.spawn_hex = spawn_hex;
            fresh.position = position;
            fresh.facing_degrees = facing_degrees;
            fresh.record = record;
            // Кэш «рендеру уже сказали, что в руке» — про прошлую карту, и её моделей здесь нет.
            fresh.drawn_prop_kind = None;
            // Память боя: в кого стреляли и куда бежать докладывать — номера тел ПРОШЛОЙ карты.
            fresh.shot_at_from = None;
            fresh.reported_enemy_at = None;
            fresh.reported_enemy_reporter = None;
            fresh.civilian_point = None;
        }
    }
    for (&index, &(_, stance)) in squad_bodies.iter().zip(carried_poses.iter()) {
        let entry = &mut placements[index];
        // `sub_514AF0` (скафандр): в скафандре не приседают. Тело приезжает стоя — то же, что
        // сделал бы и сам оригинал, откажи он в приседе на этой карте.
        if stance.is_crouching() && !entry.can_crouch() {
            continue;
        }
        entry.stance = stance;
    }

    // **`R8`: связка «член отряда → тело» переезжает БЕЗ переприсвоения.** Обе половины здесь,
    // а вторая — в возврате ниже, потому что окончательный номер выдаёт посадка ([`seat_bodies`],
    // в конструкторе сцены):
    //
    // * `preassigned` — номера, которые тело УЖЕ носит в живом реестре ([`super::entities`]):
    //   посадка не выдаст ему новый, а обновит запись в его собственном слоте. `[ДИЗ 0x5107C0]`
    //   слот 8/11 тела ПЕРЕСТАВЛЯЮТ, записи не пересоздают — номер сущности переживает карту.
    // * `squad_member_bodies` — по одному ИНДЕКСУ прохода на члена отряда, в порядке `members`:
    //   у приехавшего это `0..squad_landed` (посадка `squad::land` идёт по членам); у отряда,
    //   сформированного таблицей ЭТОЙ карты, — индексы строк `team == "player"` в том же порядке,
    //   в каком их берёт [`Squad::form`]. Конструктор по нему и по карте посадки пишет
    //   [`SquadMember::body`].
    let preassigned: BTreeMap<usize, usize> = match incoming {
        Some(value) => squad_bodies
            .iter()
            .zip(value.squad.members.iter())
            .filter_map(|(&index, member)| {
                member
                    .body
                    // ⛔ Пустой слот (тело погибло) — не ошибка, а «собрать заново»: ровно тот же
                    // смысл, что у `None` в прежнем `Incoming::carried_bodies`.
                    .filter(|&slot| registry.is_occupied(slot))
                    .map(|slot| (index, slot))
            })
            .collect(),
        None => BTreeMap::new(),
    };
    let squad_member_bodies: Vec<Option<usize>> = match incoming {
        // Приехавший отряд: член `i` — это тело `landed[i]`, то есть проход с индексом `i`.
        // Члены, которым клеток не хватило (`landed` короче), тела на этой карте не имеют.
        Some(_) => (0..squad_landed).map(Some).collect(),
        // Свой отряд: [`Squad::form`] берёт строки `team == "player"` слева направо — те же
        // индексы, что легли в реестр прохода.
        None => placed_bodies
            .iter()
            .enumerate()
            .filter(|(_, body)| body.section == Section::People && Squad::is_member(body))
            .map(|(index, _)| Some(index))
            .collect(),
    };

    let mut kinds: Vec<CharacterKindInput> = Vec::new();
    let mut kind_cache: BTreeMap<String, usize> = BTreeMap::new();
    // The PROP half of `kind_cache` -- only the models an item names, so that the
    // scene's own lookup ([`GameScene::prop_kind_of`]) cannot accidentally answer with a BODY skin
    // that happens to share a path. Filled in the people loop below.
    let mut prop_kinds: BTreeMap<String, usize> = BTreeMap::new();
    let mut clip_caches = ClipCaches {
        pools: BTreeMap::new(),
        clips: BTreeMap::new(),
        species: BTreeMap::new(),
    };
    // Parallel to `placements` -- `None` for every body that never resolves a species (a
    // vehicle, a trader, a failed skin), filled in the people loop below. `R4a2`: это становится
    // полем `Body::stance_pools` ВНУТРИ записи реестра, а не отдельным хранилищем сцены; кладёт его
    // туда `seat_bodies`. См. `BodyPools` — там про то, зачем уровень держит оба блока póз.
    let mut stance_pools: Vec<Option<BodyPools>> = (0..placements.len()).map(|_| None).collect();
    let mut characters: Vec<PlacedCharacterInstance> = Vec::new();
    // ⛔ `placements[i]` и `characters[i]` — НЕ одно и то же тело: торговцы и всякий сбой резолва
    // пропускают `characters.push`, и с первого же пропуска нумерации расходятся. См.
    // `PopulationAssembly::drawn` — там измерение, ради которого это заведено.
    let mut drawn: Vec<Option<usize>> = vec![None; placements.len()];
    let (mut tech_skipped, mut trader_skipped, mut people_skipped) = (0usize, 0usize, 0usize);
    // Which species-matrix column each body ended up in, for the load summary -- the one place
    // the equipment-derived class is visible without a renderer attached.
    let mut class_counts: BTreeMap<WeaponClass, usize> = BTreeMap::new();

    let mut tech_drawn = 0usize;
    // Таблица торговцев нужна ЗДЕСЬ, потому что рисуется и торговец тоже.
    // Читается только когда на карте есть хоть одна строка секции `traders` — на большинстве карт
    // их нет, и лишнего файла никто не откроет.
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
    // `.enumerate()` over the SAME `placed_bodies` order `placements` above was built from
    // (`.iter()` there, `.into_iter()` here -- neither reorders) -- M5.5b's own way to write
    // `walk_speed` back onto `placements[placement_index]` once `class` is known, without needing
    // a second lookup key (`hex`/`record` are not guaranteed unique enough on their own: several
    // bodies from one `quantity > 1` spawn-table row share a `record`).
    for (placement_index, placed) in placed_bodies.into_iter().enumerate() {
        match placed.section {
            // M4 phase 3: a `tech.txt` body is a full skinned model animated by the same
            // seven-action mechanism a person is, only joined through `species/vehicle.txt`
            // rather than through an `animations` column (`logic::people`'s module doc).
            Section::Vehicles => {
                // A vehicle's walking speed comes back out of here, measured off its own
                // `Walk` clip -- see `resolve_vehicle_idle_pools`.
                let mut vehicle_walk_speed = None;
                // Слот, в который ляжет тело, если резолв удастся: `resolve_vehicle_body` делает
                // РОВНО один `characters.push` и только на пути `true`.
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
            // Торговец рисуется тем же путём, что и человек.
            //
            // ⛔ Прежняя строка здесь гласила «никакая таблица скинов и видов не стоит за личностью
            // торговца», и это было неверно: [ДАН] `Scripts/Logic/traders.txt` несёт строки
            // `skin` и `animations` на каждую из пятнадцати колонок (`samlee` → скин `samlee`,
            // виды `scripts/species/dwarf.txt`), и порт их уже разбирал — `TraderInfo::skin` и
            // `TraderInfo::animations` лежали разобранными и не читались никем.
            //
            // Замер владельца 2026-08-20 («Сам-Ли не оказалось в доме» на `china_town`) — это и
            // есть: тело размещалось, логика его знала, а фигуры на карте не было ни у одного из
            // трёх торговцев.
            Section::Traders | Section::People => {}
        }
        // Откуда берутся модель и виды движений. Секция решает ТАБЛИЦУ, дальше путь один.
        let (body_skin, body_animations) = match placed.section {
            Section::People => {
                let Some(person) = people.people.get(&placed.person) else {
                    // Defensive: `populate` already checked this name against `people.people`
                    // before placing the body, so this is unreachable on real data -- kept as a
                    // diagnosed skip rather than a panic/`.expect`, matching this crate's
                    // panic-free data paths.
                    people_skipped += 1;
                    diagnostics.insert(format!(
                        "population: record {}: {:?} vanished from people.txt after placement",
                        placed.record, placed.person
                    ));
                    continue;
                };
                // Скин тела по надетой броне — `[ДИЗ sub_548020]` бит 2 (+0x1C):
                // `sub_520630(&it, 2, 0x10)` = первый предмет ГРУППЫ 2 (Body) класса 16; нет
                // брони -> код 1 (`norm`, базовый `skin`), есть -> `sub_4714C0(info)` =
                // колонка `suit` брони (`ArmorInfo+0x64`, коды `sub_535750`: norm/suit1..4/
                // scuba). Код -> одна из шести строк `HumanInfo` (`sub_5193A0`: skin,
                // Suit1..4, Scuba; порт -- `SuitCode::body_skin`). Оригинал пересчитывает это
                // при каждой смене брони (`sub_5479D0` -> `sub_449430`); на пути загрузки
                // достаточно выбрать скин один раз -- экипировка спавна тут уже разложена.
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
            // Отсечено `match`'ем выше: машина уходит своим путём и до сюда не доходит.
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
        // `sub_548020`: the ACTIVE item picks the species-matrix column AND the prop drawn in
        // that hand -- both come off the ONE live-inventory resolution
        // ([`Self::active_held_item`]; [ДИЗ 0x548098..0x548105]: one `sub_516A10(inv, 0x305)`
        // call, `sub_449850` sets class + model name off it, slot 3 is never read). Reading the
        // SPAWN columns here was KDR-129's defect: a squad member recruited on another map
        // arrives with `SquadMember::items` empty (the known `KNOWN_DIVERGENCES` entry) while his
        // live record (R8) carries the weapon -- his prop followed the inventory, his column
        // stayed `Freehands`, and the owner got «дробовик в одной руке». For a body seated from
        // the table the two answers coincide: [`crate::logic::loadout::equip`] fills the hands
        // group from the same cells. Bodies with empty hands (or an item whose `hold_type`
        // selects nothing) stay in `Freehands` -- `hold::weapon_class_of`'s own fallback,
        // spelled out.
        let held_item = placements
            .get(placement_index)
            .and_then(|entry| GameScene::active_held_item(entry, &item_tables));
        // `-give`: substitutes the resolved override for whatever THIS body's own `hands`
        // named, but only when the body was already going to hold something (`give_override`
        // wins over the body's own resolution via `.or`, so an unresolved `-give` name -- already
        // diagnosed above -- falls straight back to it). An empty-handed body's `held_item` is
        // `None` here and stays `None`, which is what keeps every civilian/vehicle/trader out of
        // reach of the flag (this function's own "`-give`" doc section above).
        let substituted = held_item.is_some() && give_override.is_some();
        let held_item = if held_item.is_some() {
            give_override.clone().or(held_item)
        } else {
            held_item
        };
        // The SAME substitution, in the half every combat consumer actually reads -- this
        // function's own "Подмена доходит и до ИНВЕНТАРЯ" doc section. Same bodies, same
        // condition (`substituted` is exactly the branch above having fired), so the flag's reach
        // does not widen: an empty-handed body keeps its empty hands here too.
        if substituted {
            if let (Some(item), Some(entry)) =
                (give_carried.as_ref(), placements.get_mut(placement_index))
            {
                // `Group::Hands` is ONE slot (`death::GROUP_STARTS`), and `insert` reports a full
                // group rather than growing a bounded one -- so whatever the spawn table put
                // there has to come out first, which is also what "substitute" means: the body
                // holds the given item INSTEAD of its own weapon, not alongside it.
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
        // M4 phase B: the prop is an ordinary character kind (same `.SKIN` reader, same
        // `units.shader` materials, same dedup by normalized path), so 20 bodies carrying one
        // weapon share ONE mesh/texture/index buffer. A prop whose skin does not resolve is
        // diagnosed by `resolve_character_kind` and leaves the body empty-handed on screen rather
        // than failing it.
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
        // 2026-08-14 (round 3), re-keyed 2026-08-20: the SAME resolution, run over every item
        // this body carries, so the prop can follow the ACTIVE item at runtime (`GraphHuman` slot 9
        // reads `sub_516A10(inv, 0x305)`, never slot 3 — [`GameScene::prop_kinds`]' own doc).
        // Only the hand-holdable classes are worth a `.SKIN`: `sub_52D0E0`'s group-3 whitelist is
        // exactly the set an item can be active-and-drawn from.
        //
        // The map is keyed by MODEL and shared by the whole level: what a body carries only decides
        // which models get uploaded, never who may draw them. Keying it by slot (which this port
        // did until the owner's 2026-08-20 measurement) went stale the moment an item moved.
        let carried_props: Vec<(String, crate::logic::items::ItemKind)> = placements
            .get(placement_index)
            .map(|entry| {
                entry
                    .inventory
                    // `Group::Everything` is slot 1 to the end and INCLUDES the hands (slot 3) --
                    // the ring excludes them, this map must not (the hands are what the active item
                    // falls back to).
                    .iter_group(crate::logic::death::Group::Everything)
                    .filter(|(_slot, item)| carried::fits_in_hands(item))
                    .filter_map(|(_slot, item)| Some((item.sys_name()?.to_owned(), item.table()?)))
                    .collect()
            })
            .unwrap_or_default();
        for (sys_name, kind) in carried_props {
            // `resolve_as`, not `resolve`: the TABLE is already known from the `Carried` variant,
            // so nothing is guessed here (`hold::resolve`'s own doc: guessing gets `fiery_grenade`
            // wrong). `GameScene::prop_kind_of` makes the same two hops at draw time.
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
            // What the renderer is about to be built with -- the diff in `GameScene::render` is
            // measured against this, so a body whose active item IS what it spawned holding never
            // pushes an override at all.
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
        // b: `logic::movement::walking_speed`'s own root-motion measurement, off the FIRST clip
        // in this body's `Walk` pool (`PopulationPlacement::walk_speed`'s own doc: any clip in the
        // pool is an equally valid sample, and this needs exactly ONE deterministic number, not a
        // per-variant one). `None` when the pool itself is empty -- diagnosed, not silently
        // swallowed, since a body with no measurable walk speed cannot be sent on a route later.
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
        // The other three cells' speeds, measured exactly the way `walk_speed` just was
        // -- the `Run` row standing, and both rows again in the `Sit` block. An empty pool is NOT
        // diagnosed for any of these three (unlike `walk`'s): most shipped species/class cells
        // genuinely have no run clip, 166 of 272 `Sit`/`Run` cells are blank and whole species
        // leave the entire `Sit` block blank (measured), and `can_run`/the crouch `Stay` fallback
        // turn those into a veto and a render fallback rather than into a fault.
        let measure = |pool: &Arc<[Arc<Clip>]>| {
            pool.first()
                .map(|clip| movement::walking_speed(clip, anispeed))
        };
        let run_speed = measure(&idle_pools.stand.run);
        let crouch_walk_speed = measure(&idle_pools.crouch.walk);
        let crouch_run_speed = measure(&idle_pools.crouch.run);
        // `can_run`'s clip-count term is a property of the `(stance, class, Run)` CELL, so
        // both stance blocks' counts are kept and the live verdict is recomputed whenever the
        // stance changes (`PopulationPlacement::run_clips_by_stance`'s own doc).
        let run_clips_by_stance = [idle_pools.stand.run.len(), idle_pools.crouch.run.len()];
        // `sub_514A70`, resolved from this body's worn armour, its species-matrix column, and
        // whether the STANDING column's `Run` cell resolved anything at all -- standing because
        // that is the stance a body starts in (`movepoints::can_run`'s own doc for what each term
        // rests on).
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
            // Снимок пути `species/*.txt` — единственный читатель
            // [`GameScene::reread_weapon_class`], см. док поля.
            entry.animations = body_animations.clone();
        }
        if let Some(slot) = stance_pools.get_mut(placement_index) {
            *slot = Some(idle_pools.clone());
        }
        let rng_seed = rng.next_below(SEED_DRAW_RANGE);
        if let Some(slot) = drawn.get_mut(placement_index) {
            *slot = Some(characters.len());
        }
        // Блок клипов той стойки, в которой тело РЕАЛЬНО стоит, а не всегда стоячий — тот же
        // выбор, что делает `GameScene::set_stance` (`sub_449800`), только на загрузке. Значим он
        // ровно для приехавшего присевшим отрядного бойца: у всех прочих стойка здесь всё ещё
        // конструкторская `SimpleStand`. `crouch.stay` гарантированно непуст
        // (`BodyPools::crouch`'s doc: пустой блок `Sit` откатывается к стоячему `Stay`).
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

    // Вторая половина восстановления позы (первая — стойка, до цикла): ПОХОДКА, и только
    // теперь, потому что её вето читает `can_run`, который цикл выше и посчитал.
    for (&index, &(gait, _)) in squad_bodies.iter().zip(carried_poses.iter()) {
        let entry = &mut placements[index];
        // `sub_514A70`, пересчитанный под ту стойку, в которой тело реально приехало — цикл выше
        // считал его для стоячего блока (`run_clips_by_stance[0]`), а приехать можно и присевшим.
        // Ровно то же делает `GameScene::set_stance` шагом 3.
        entry.can_run = entry.can_run_in(entry.stance);
        // ⛔ Через `sub_545F70`, а НЕ присваиванием: вето «может ли это тело бежать» (снаряжение,
        // скафандр, отсутствие клипа `Run` в текущей клетке) обязано пережить переезд и МОЛЧА
        // заменить бег шагом персонально перегруженному бойцу — это единственный законный способ
        // погасить бег, и переносом позы он гаситься не должен.
        entry.gait = movepoints::set_gait(entry.gait, gait, entry.can_run).gait;
        let (stance, gait) = (entry.stance, entry.gait);
        if let (Some(unit_inv), Some(movement)) = (unit_inv.as_ref(), entry.movement.as_mut()) {
            // `sub_583730` — та же формула, что перезапускают `GameScene::set_gait`/`set_stance`.
            // Снимок `mp_per_hex` брался при «шаг / стоя» (см. `character_movement`'s call site
            // выше), а тело приехало в другой позе: без этого бег стоил бы как шаг, а присед — как
            // стойка, и подсветка дальности хода врала бы на первом же ходу новой карты.
            movement.mp_per_hex =
                movepoints::mp_per_hex(movement.dexterity, stance, gait, unit_inv);
        }
    }

    // How many bodies actually got a prop resolved into their hand (M4 phase B) -- the load
    // summary's only visible handle on the feature without a framebuffer. Counted off the
    // COMMITTED bodies, not incremented while resolving: a body whose clip pool fails to resolve
    // after its prop did is skipped entirely, and must not show up here.
    let held_drawn = characters
        .iter()
        .filter(|character| character.held_kind.is_some())
        .count();

    // In `WeaponClass::ALL` (shipped column) order, since `WeaponClass: Ord` follows it.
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
