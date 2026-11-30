//! Таблицы заселения: ИИ, фракции, паника, торговцы — кэш и загрузка.

use super::*;

/// Таблицы заселения скриптового прохода, прочитанные ОДИН раз на карту. Пак и правка данных за время карты не меняются, а `_bus_turn.act` зовёт `spawnz` каждый ход — без кеша каждый вызов заново распаковывал и разбирал люди/предметы/ИИ/фракции/панику/локализацию/шейдер видов.
/// Диагностика чтения хранится рядом и отдаётся каждому проходу, как если бы он читал сам.
#[derive(Default)]
pub(in crate::level::scene) struct PopulationTablesCache {
    pub(super) loaded: Option<(Option<PopulationTables>, BTreeSet<String>)>,
}

impl PopulationTablesCache {
    /// Таблицы карты `level_name` без подмены `-give` (скриптовый проход её не знает): из кеша, при первом вызове — чтением.
    pub(super) fn get_or_load(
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

/// Таблицы, которые заселение читает один раз: люди и техника, спавн, шейдер видов, предметы, ИИ, фракции и паника.
#[derive(Clone)]
pub(super) struct PopulationTables {
    pub(super) people: PeopleTables,
    pub(super) level_thresholds: crate::logic::experience::LevelThresholds,
    pub(super) locale2: crate::data::locale2::Locale2,
    pub(super) table: crate::logic::spawn::SpawnTable,
    pub(super) units_shader: Arc<ShaderFile>,
    pub(super) item_tables: ItemTables,
    pub(super) item_sets: ItemSets,
    pub(super) give_override: Option<hold::HeldItem>,
    pub(super) give_carried: Option<carried::Carried>,
    pub(super) unit_inv: Option<unit_inv::UnitInv>,
    pub(super) ai_table: ai_table::AiTable,
    pub(super) alignment_graph: alignment::Alignment,
    pub(super) panic_table: panic::PanicTable,
}

/// Итог развилки «приехали / своя карта»: тела, ключи товара и перенумерация — одним типом, чтобы тройку было видно по имени, а не по трём строкам аннотации.
pub(super) type SeatedBodies = (
    Vec<PlacedCharacter>,
    BTreeMap<usize, Vec<carried::Carried>>,
    Vec<Option<usize>>,
);

/// Таблицы заселения, не зависящие от уровня, — разобраны ОДИН раз на запуск ([`Assets::memo`]) и параллельно. Каждый шаг хранит и свою диагностику: [`PopulationTables::load`] проигрывает её в прежнем порядке при каждой загрузке, как если бы читал сам, а на ошибке, обрывавшей прежнее чтение, останавливается там же.
pub(super) struct SharedPopulation {
    pub(super) people: Result<PeopleTables, String>,
    level_thresholds: (crate::logic::experience::LevelThresholds, Option<String>),
    locale2: crate::data::locale2::Locale2,
    pub(super) units_shader: Result<Arc<ShaderFile>, String>,
    item_tables: (ItemTables, Option<String>),
    item_sets: (ItemSets, Option<String>),
    unit_inv: (Option<unit_inv::UnitInv>, Option<String>),
    ai: (
        ai_table::AiTable,
        alignment::Alignment,
        panic::PanicTable,
        BTreeSet<String>,
    ),
}

/// Файлы заселения, общие всем уровням, из кеша запуска либо разобранные параллельно (rayon). Читает только `assets`: состояния потока (кампания, подмены) не трогает.
pub(super) fn shared_population(assets: &Assets) -> Arc<SharedPopulation> {
    assets.memo().get_or_make("population-shared", || {
        let mut people = None;
        let mut level_thresholds = None;
        let mut locale2 = None;
        let mut units_shader = None;
        let mut item_tables = None;
        let mut item_sets = None;
        let mut unit_inv_loaded = None;
        let mut ai = None;
        rayon::scope(|scope| {
            scope.spawn(|_| {
                people = Some(PeopleTables::load(assets).map_err(|error| error.to_string()));
            });
            scope.spawn(|_| {
                // Пороги уровней `Scripts/Logic/levelups.txt` ≙ синглтон `sub_52BA60` (`sub_524FB0` читает файл
                // по имени из `{ДАН 0x703800}`, строка за строкой в int). Нечитаемый файл — диагностика и
                // единственный порог 0 (у всех уровень 0, повышение не приходит).
                level_thresholds = Some(
                    match assets
                        .asset_bytes("scripts/logic/levelups.txt")
                        .map_err(|error| format!("scripts/logic/levelups.txt: {error}"))
                        .and_then(|bytes| crate::logic::experience::LevelThresholds::parse(&bytes))
                    {
                        Ok(thresholds) => (thresholds, None),
                        Err(error) => (
                            crate::logic::experience::LevelThresholds::parse(b"0")
                                .expect("порог 0 читается"),
                            Some(format!("population: levelups.txt unreadable ({error})")),
                        ),
                    },
                );
            });
            scope.spawn(|_| {
                // Биография для `HeroInfoScreen` живёт в ОВЕРЛЕЕ, а не в таблице: колонка `description` в `people.txt` — `-` во всех 166 строках (замер), настоящий текст — `people.<sys_name>.description` в `Scripts/pol/locale2.txt` (317 ключей `people.*`). `PeopleTables::localize` нарочно не вливает его в `PersonInfo::description` (экрана для него не было); теперь экран есть, и его загрузчик читает оверлей напрямую, как та пометка и предписывала.
                locale2 = Some(crate::data::locale2::Locale2::load_or_empty(assets));
            });
            scope.spawn(|_| {
                units_shader = Some(shared_shader(assets, UNITS_SHADER_PATH));
            });
            scope.spawn(|_| {
                // Что тело держит в руках, решает, из какой КОЛОНКИ `species/*.txt` берутся его клипы (`crate::logic::hold`). Таблица, которая не грузится, диагностируется и заменяется пустой, уровень не падает: тогда каждое тело разрешается в `hold::EMPTY_HANDS_CLASS` — поведение порта до появления класса.
                item_tables = Some(match ItemTables::load(assets) {
                    Ok(tables) => (tables, None),
                    Err(error) => (
                        ItemTables::default(),
                        Some(format!(
                            "population: item tables unreadable ({error}); every body falls back to \
                 {:?} animations",
                            hold::EMPTY_HANDS_CLASS
                        )),
                    ),
                });
            });
            scope.spawn(|_| {
                // Ячейка `hands` таблицы спавна называет НАБОР `item_sets.txt`, а не предмет напрямую (замер — в доке `crate::logic::hold::hands_item_name`): без наборов ни одно тело не разрешает оружие, поэтому нечитаемый файл диагностируется так же.
                item_sets = Some(match ItemSets::load(assets) {
                    Ok(sets) => (sets, None),
                    Err(error) => (
                        ItemSets::default(),
                        Some(format!(
                            "population: item_sets.txt unreadable ({error}); every body falls back to \
                 {:?} animations",
                            hold::EMPTY_HANDS_CLASS
                        )),
                    ),
                });
            });
            scope.spawn(|_| {
                // `Scripts/pol/unit_inv.txt`: своя форма файла, вне `Scripts/Logic/` (`logic::unit_inv`). Отсутствие/неразбор — диагностика, как у таблиц выше; тогда `movement` всех расстановок `None`.
                unit_inv_loaded = Some(match unit_inv::load(assets) {
                    Ok(load) => (Some(load.inv), None),
                    Err(error) => (
                        None,
                        Some(format!(
                            "population: unit_inv.txt unreadable ({error}); movement points unavailable"
                        )),
                    ),
                });
            });
            scope.spawn(|_| {
                let mut notes = BTreeSet::new();
                let (ai_table, alignment_graph, panic_table) =
                    PopulationTables::load_ai_tables(assets, &mut notes);
                ai = Some((ai_table, alignment_graph, panic_table, notes));
            });
        });
        let missing = "rayon::scope дождался всех задач";
        SharedPopulation {
            people: people.expect(missing),
            level_thresholds: level_thresholds.expect(missing),
            locale2: locale2.expect(missing),
            units_shader: units_shader.expect(missing),
            item_tables: item_tables.expect(missing),
            item_sets: item_sets.expect(missing),
            unit_inv: unit_inv_loaded.expect(missing),
            ai: ai.expect(missing),
        }
    })
}

impl PopulationTables {
    /// Читает все таблицы заселения; `None` — без людей, спавн-таблицы или шейдера видов населения нет вовсе (причина уже записана в `diagnostics`). Генератор не трогает.
    pub(super) fn load(
        assets: &Assets,
        level_name: &str,
        give: Option<&str>,
        diagnostics: &mut BTreeSet<String>,
    ) -> Option<Self> {
        Self::load_for_arrival(assets, level_name, give, diagnostics, false)
    }

    pub(super) fn load_for_arrival(
        assets: &Assets,
        level_name: &str,
        give: Option<&str>,
        diagnostics: &mut BTreeSet<String>,
        has_incoming: bool,
    ) -> Option<Self> {
        // Всё, что не зависит от уровня, — из кеша запуска; порядок диагностики и обрыва тот же, что при прежнем последовательном чтении.
        let shared = shared_population(assets);
        let people = match &shared.people {
            Ok(people) => people.clone(),
            Err(error) => {
                diagnostics.insert(format!("no population: {error}"));
                return None;
            }
        };
        let (level_thresholds, note) = shared.level_thresholds.clone();
        diagnostics.extend(note);
        let locale2 = shared.locale2.clone();
        let table = match load_spawn_table(assets, level_name) {
            Ok(table) => table,
            Err(crate::logic::spawn::SpawnFileError::Read { error, .. })
                if has_incoming && error.kind() == std::io::ErrorKind::NotFound =>
            {
                // Пустая модовая карта без NPC всё равно должна принять отряд.
                crate::logic::spawn::SpawnTable {
                    level: level_name.to_owned(),
                    entries: Vec::new(),
                }
            }
            Err(error) => {
                diagnostics.insert(format!("no population: cannot read spawn table: {error}"));
                return None;
            }
        };
        let units_shader = match &shared.units_shader {
            Ok(shader) => Arc::clone(shader),
            Err(error) => {
                diagnostics.insert(format!("no population: {UNITS_SHADER_PATH}: {error}"));
                return None;
            }
        };
        let (item_tables, note) = shared.item_tables.clone();
        diagnostics.extend(note);
        let (item_sets, note) = shared.item_sets.clone();
        diagnostics.extend(note);
        let (give_override, give_carried) = Self::resolve_give(give, &item_tables, diagnostics);
        let (unit_inv, note) = shared.unit_inv.clone();
        diagnostics.extend(note);
        let (ai_table, alignment_graph, panic_table, notes) = shared.ai.clone();
        diagnostics.extend(notes);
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
    pub(super) fn resolve_give(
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
    pub(super) fn load_ai_tables(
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

/// Таблица торговцев нужна, только если в списке есть хоть одно тело секции `traders`.
pub(super) fn load_trader_table(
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
