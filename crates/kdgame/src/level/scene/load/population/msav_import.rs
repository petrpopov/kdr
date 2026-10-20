//! Перевод `.sav` оригинала в сейв порта: тела, трупы, предметы на полу, отряд, записи героев.
//!
//! Простые куски, кампания скриптов и журнал переводит логический слой
//! ([`crate::logic::saves::msav::import`]); здесь — то, что без таблиц игры и сетки уровня
//! собрать нельзя: запись тела порта ([`PopulationPlacement`]) несёт сто с лишним полей, из них
//! больше половины — снимок строк `people.txt`/`tech.txt`/`item_sets.txt`. Поэтому тело строится
//! тем же [`build_fresh_placement`], что и расстановка, а поверх кладётся то, что хранит
//! оригинал: место, курс, склад по ячейкам, здоровье, опыт, характеристики, походка и стойка.

use super::*;
use crate::logic::death::{DeathStrategy, Group, Inventory, WorldDrops, GROUPS};
use crate::logic::experience::Experience;
use crate::logic::health::Health;
use crate::logic::hero_records::HeroRecord;
use crate::logic::levelup;
use crate::logic::movepoints::{Gait, Stance};
use crate::logic::people::{PersonInfo, PersonRole};
use crate::logic::saves::msav::{
    self, chunks, display, entities, fields::GAME_2002_VERSION, logic_frame, players, scripts,
    things::Thing,
};
use crate::logic::saves::{
    SaveBody, SaveCorpse, SaveData, SaveDepot, SaveError, SaveSpectator, SaveSquad, SaveSquadMember,
};

/// Итог перевода: модель порта и отчёт.
pub struct Imported {
    pub data: SaveData,
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub report: msav::ImportReport,
}

fn format_error(message: impl Into<String>) -> SaveError {
    SaveError::Format(message.into())
}

/// Сторона тела по младшему байту слова вида (`HumanEntity::word`): строка столбца `team`.
fn team_of(word: u32) -> &'static str {
    match word & 0xFF {
        1 => "none",
        2 => "enemy",
        4 => "player",
        8 => "civilian",
        _ => "",
    }
}

/// Раздел и вид записи по классу тела.
fn section_of(class: entities::BodyClass) -> Section {
    match class {
        entities::BodyClass::Human => Section::People,
        entities::BodyClass::Vehicle => Section::Vehicles,
        entities::BodyClass::Trader => Section::Traders,
    }
}

/// Ближайший к точке гекс сетки (по трём осям): оригинал хранит место числами, порт — гексом.
fn nearest_hex(grid: &Grid, position: [f32; 3]) -> usize {
    grid.hexes
        .iter()
        .enumerate()
        .map(|(index, hex)| {
            let delta = [
                hex.center[0] - position[0],
                hex.center[1] - position[1],
                (hex.center[2] - position[2]) * 0.5,
            ];
            (
                index,
                delta[0] * delta[0] + delta[1] * delta[1] + delta[2] * delta[2],
            )
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(0, |(index, _)| index)
}

/// Группа склада по номеру группы оригинала (`sub_57C640`: 1, 2, 3, 4, 5, 7).
fn group_of(code: u32) -> Option<Group> {
    Some(match code {
        1 => Group::Head,
        2 => Group::Body,
        3 => Group::Hands,
        4 => Group::KneeLeft,
        5 => Group::KneeRight,
        7 => Group::Backpack,
        _ => return None,
    })
}

/// Сверка предметов сейва с таблицами игры. Предмет без строки в таблице отбрасывается; оружие с
/// именем вида `w06_eagle6` (так зовёт его набор данных мода: калибр в десятых и имя строки)
/// переименовывается в `eagle6`, когда такая строка есть и её калибр совпадает с `06`: совпадение
/// калибра — проверка, что это то же оружие, а не однофамилец.
struct ItemFilter<'a> {
    tables: Option<&'a ItemTables>,
    renamed: BTreeMap<String, String>,
    dropped: BTreeSet<String>,
}

impl<'a> ItemFilter<'a> {
    fn new(tables: Option<&'a ItemTables>) -> Self {
        Self {
            tables,
            renamed: BTreeMap::new(),
            dropped: BTreeSet::new(),
        }
    }

    /// Имя оружия без префикса `wNN_`, если префикс есть и калибр строки таблицы ему равен.
    fn unprefixed_weapon(tables: &ItemTables, name: &str) -> Option<String> {
        let rest = name.strip_prefix('w')?;
        let (digits, base) = rest.split_once('_')?;
        let tenths: u32 = digits.parse().ok().filter(|_| digits.len() == 2)?;
        let row = tables.weapons.get(base)?;
        ((row.caliber * 10.0).round() as u32 == tenths).then(|| base.to_owned())
    }

    fn known(tables: &ItemTables, name: &str) -> bool {
        tables.weapons.contains_key(name)
            || tables.ammunition.contains_key(name)
            || tables.armors.contains_key(name)
            || tables.equipment.contains_key(name)
            || tables.grenades.contains_key(name)
    }

    /// Оставить ли предмет (имя оружия при этом может быть исправлено).
    fn keep(&mut self, thing: &mut Thing) -> bool {
        let Some(tables) = self.tables else {
            return true;
        };
        if thing.class == "MoneyThing" {
            return true;
        }
        if !Self::known(tables, &thing.name) {
            let fixed = (thing.class == "WeaponThing")
                .then(|| Self::unprefixed_weapon(tables, &thing.name))
                .flatten();
            let Some(fixed) = fixed else {
                self.dropped
                    .insert(format!("{} ({})", thing.name, thing.class));
                return false;
            };
            self.renamed.insert(thing.name.clone(), fixed.clone());
            thing.name = fixed;
        }
        if let Some(inner) = thing.loaded.as_mut() {
            if !self.keep(inner) {
                thing.loaded = None;
            }
        }
        true
    }

    fn into_notes(self) -> Vec<String> {
        let mut notes = Vec::new();
        if !self.renamed.is_empty() {
            notes.push(format!(
                "оружие переименовано по калибру (wNN_имя -> имя): {:?}",
                self.renamed
            ));
        }
        if !self.dropped.is_empty() {
            notes.push(format!(
                "предметы сейва, которых нет в таблицах игры (не перенесены): {:?}",
                self.dropped
            ));
        }
        notes
    }
}

/// Склад тела: предметы встают в те же ячейки, что у оригинала (границы групп те же —
/// [`crate::logic::death::GROUP_STARTS`]).
fn inventory_of(items: &[(u32, Thing)], notes: &mut Vec<String>) -> Inventory<carried::Carried> {
    let mut inventory = Inventory::new();
    for (slot, thing) in items {
        let Some(item) = thing.to_carried() else {
            notes.push(format!(
                "предмет {} класса {} не перенесён",
                thing.name, thing.class
            ));
            continue;
        };
        inventory.grow_to(*slot as usize + 1);
        inventory.place(*slot as usize, item);
    }
    inventory
}

/// Характеристики по блоку B (здоровье, мудрость, мораль, точность, сила, реакция, механика,
/// ловкость, зрение): восемь сумм прокачки порта — разница с базой строки `people.txt`.
fn levelup_of(person: &PersonInfo, stats: [i32; 8], sight: f32) -> [i32; levelup::TRAIT_COUNT] {
    let mut out = [0; levelup::TRAIT_COUNT];
    let [_health, wisdom, _morale, accuracy, strength, reaction, mechanics, dexterity] = stats;
    out[levelup::STRENGTH] = strength - person.strength;
    out[levelup::DEXTERITY] = dexterity - person.dexterity;
    out[levelup::REACTION] = reaction - person.reaction;
    out[levelup::ACCURACY] = accuracy - person.accuracy;
    out[levelup::WISDOM] = wisdom - person.wisdom;
    out[levelup::MECHANICS] = mechanics - person.mechanics;
    out[levelup::SIGHT] = (sight - person.sight_radius as f32).round() as i32;
    out
}

/// Блок B контекста человека (`sub_518140`): десять слов.
fn block_b_stats(block: &[u32; 10]) -> ([i32; 8], f32) {
    let value = |index: usize| block[index] as i32;
    (
        [
            value(0),
            value(1),
            value(2),
            value(3),
            value(4),
            value(5),
            value(6),
            value(7),
        ],
        f32::from_bits(block[8]),
    )
}

/// Подкоманда и показ тела в записи порта.
fn apply_human(
    placement: &mut PopulationPlacement,
    context: &entities::HumanContext,
    person: Option<&PersonInfo>,
    graph: Option<&entities::Graph>,
) {
    let (stats, sight) = block_b_stats(&context.block_b);
    let a = |index: usize| context.a(index) as i32;
    // Блок A: уровень, опыт, свободные очки, мораль (`sub_516680`: +0x10, +0x14, +0x18, +0x24).
    placement.experience = Some(Experience {
        level: a(4),
        exp: a(5),
        free_points: a(6),
        morale: a(9),
        morale_max: stats[2],
    });
    // `A[0]` — звание (`sub_5166A0`; конструктор `sub_511DF0` кладёт туда колонку `rank`, `{ДИЗ 0x511E12}`).
    placement.rank = a(0);
    placement.health = Some(Health {
        current: a(7),
        max: stats[0],
    });
    if let Some(person) = person {
        placement.levelup = levelup_of(person, stats, sight);
    }
    // Очки хода: слово `A[3]` — у мирных и врагов ровно очки хода тела (15 у домохозяйки, 27 у подростка, 71–73
    // у охранника); у героев оно вырастает за предел (ускорители), поэтому берётся не выше очков начала хода.
    if let Some(turn_start) = placement
        .movement
        .as_ref()
        .map(|movement| movement.turn_start_mp)
    {
        placement.current_mp = Some(a(3).clamp(0, turn_start));
    }
    // Парные каналы A: бонус надетого и накопленная регенерация.
    placement.wisdom_bonus = a(18);
    placement.regeneration = a(19);
    placement.accuracy_bonus = a(20);
    placement.strength_bonus = a(21);
    placement.reaction_bonus = a(22);
    placement.sight_bonus = f32::from_bits(context.a(26));
    // Действующая точность ниже максимума — долг за бег.
    placement.run_accuracy_debt = (stats[3] - a(10)).max(0);
    if let Some(graph) = graph.and_then(|graph| graph.human) {
        // `GraphHuman+44`: 1 бег, 2 ходьба; `+48 == 1` присед; `+52` подрежим («никого не вижу» — 2).
        placement.gait = if graph[1] == 1 { Gait::Run } else { Gait::Walk };
        placement.stance = if graph[0] == 1 {
            Stance::Crouch
        } else {
            Stance::SimpleStand
        };
        placement.alert = graph[2] != 2;
    }
}

/// Перевести `.sav` оригинала в сейв порта.
///
/// # Errors
/// [`SaveError::Format`] — контейнер или кусок не разбираются.
#[allow(clippy::too_many_lines)]
pub fn import_original_save(bytes: &[u8], assets: &Assets) -> Result<Imported, SaveError> {
    let archive = msav::parse(bytes)?;
    let (mut data, mut report) = msav::import(bytes, assets)?;
    let level = data.header.level.clone();
    let required = |name: &str| {
        archive
            .chunk(name)
            .ok_or_else(|| format_error(format!("в сейве нет куска {name}")))
    };
    let version = archive.version;
    let mut bodies = entities::decode_versioned(required("logic_entities")?, version)?;
    let cells = display::decode_cells_versioned(required("CPOOL")?, version)?;
    let floor = display::decode_floor(required("items")?)?;
    let mut dropped = display::decode_depot(required("logic_depot")?)?;
    let ring = players::decode_versioned(required("logic_players")?, version)?;
    let (_logic, mut heroes) =
        logic_frame::decode_heroes_versioned(required("game_logic")?, version)?;
    let state = logic_frame::decode_level_versioned(required("Lvdta")?, version)?;
    let mut boxes = display::decode_bureau(required("logic_bureau")?, "logic_bureau")?;
    // Квестовые склады лежат в хвосте `logic_scr_scenes`; у игры 2002 года такого куска-кампании
    // нет (у неё свои сценарные куски), складов нет.
    let mut stashes = if version <= GAME_2002_VERSION {
        Vec::new()
    } else {
        let campaign = scripts::decode(required("logic_scr_scenes")?)?;
        scripts::decode_stashes(&campaign)?
    };
    // Предметы, которых нет в таблицах этой игры (сейв, снятый с игры с другим набором данных —
    // например с модом), в склады не попадают: имя без строки таблицы показать и использовать
    // нечем.
    let item_tables = ItemTables::load(assets).ok();
    let mut filter = ItemFilter::new(item_tables.as_ref());
    for body in &mut bodies {
        match &mut body.context {
            Some(entities::Context::Human(context)) => {
                context
                    .inventory
                    .retain_mut(|(_, thing)| filter.keep(thing));
            }
            Some(entities::Context::Trader(context)) => {
                context.stock.retain_mut(|thing| filter.keep(thing));
            }
            _ => {}
        }
    }
    dropped.retain_mut(|drop| filter.keep(&mut drop.thing));
    for hero in &mut heroes {
        hero.items.retain_mut(|(_, thing)| filter.keep(thing));
    }
    for stored in &mut boxes {
        stored.items.retain_mut(|(_, thing)| filter.keep(thing));
    }
    for stash in &mut stashes {
        stash.items.retain_mut(|thing| filter.keep(thing));
    }
    report.notes.extend(filter.into_notes());
    let mut notes = Vec::new();

    // Разрушенное на текущей карте — флаг `+400` каждого объекта уровня; дополняет дерево 2.
    let destroyed = data.destroyed.get_or_insert_with(Default::default);
    for object in state.objects.iter().filter(|object| object.destroyed) {
        destroyed
            .destroyed
            .entry(level.to_lowercase())
            .or_default()
            .insert(object.name.to_lowercase());
    }
    for name in ["Lvdta", "logic_bureau", "logic_players"] {
        if name == "Lvdta" && version <= GAME_2002_VERSION {
            continue;
        }
        report.imported.push(name.to_owned());
    }

    // Квестовые склады и ящики карты: полки по ключу `<карта>:<имя>`.
    let mut shelves = BTreeMap::new();
    for stash in &stashes {
        let items: Vec<carried::Carried> =
            stash.items.iter().filter_map(Thing::to_carried).collect();
        shelves.insert(stash.key.to_lowercase(), items);
    }
    for stored in &boxes {
        if stored.items.is_empty() {
            continue;
        }
        let key = crate::logic::container_shelves::key(&level, &stored.name);
        shelves.entry(key).or_insert_with(|| {
            stored
                .items
                .iter()
                .filter_map(|(_, thing)| thing.to_carried())
                .collect()
        });
    }
    data.depot = Some(SaveDepot {
        name: String::new(),
        items: Vec::new(),
        key: String::new(),
        shelves,
    });
    if version > GAME_2002_VERSION {
        report.imported.push("logic_scr_scenes (склады)".to_owned());
    }

    // Предметы на полу: ячейки склада логики с местами из `items`.
    let mut ground = WorldDrops::<carried::Carried>::new();
    for drop in &dropped {
        let Some(item) = drop.thing.to_carried() else {
            continue;
        };
        let position = floor
            .get(drop.floor_cell as usize)
            .map_or([0.0; 3], |cell| cell.position);
        ground.place_at(drop.slot as usize, item, position);
    }
    data.ground = Some(ground);
    for name in ["items", "logic_depot"] {
        report.imported.push(name.to_owned());
    }

    // Записи героев (хвост `game_logic`).
    let mut diagnostics = BTreeSet::new();
    let Some(tables) = PopulationTables::load(assets, &level, None, &mut diagnostics) else {
        report.notes.push(format!(
            "таблицы заселения карты {level} не прочитаны ({diagnostics:?}): тела, трупы и отряд не перенесены"
        ));
        return Ok(Imported { data, report });
    };
    // Тела, которых нет в таблицах людей и техники (чужой набор данных): рисовать нечем,
    // переносятся только известные.
    let unknown_bodies: BTreeSet<String> = bodies
        .iter()
        .filter(|body| match body.class {
            entities::BodyClass::Human => !tables.people.people.contains_key(&body.name),
            entities::BodyClass::Vehicle => !tables.people.tech.contains_key(&body.name),
            entities::BodyClass::Trader => false,
        })
        .map(|body| body.name.clone())
        .collect();
    if !unknown_bodies.is_empty() {
        report.notes.push(format!(
            "тела сейва, которых нет в таблицах людей и техники игры (не перенесены): {unknown_bodies:?}"
        ));
        bodies.retain(|body| !unknown_bodies.contains(&body.name));
    }
    let mut records = Vec::new();
    for hero in &heroes {
        let person = tables.people.people.get(&hero.name);
        let stats = [
            hero.stats[0],
            hero.stats[1],
            hero.stats[2],
            hero.stats[3],
            hero.stats[4],
            hero.stats[5],
            hero.stats[6],
            hero.stats[7],
        ];
        let levelup = person.map_or([0; levelup::TRAIT_COUNT], |person| {
            levelup_of(person, stats, hero.sight)
        });
        records.push((
            hero.name.clone(),
            HeroRecord {
                implants: hero
                    .implants
                    .iter()
                    .map(|name| carried::Carried::Implant(name.clone()))
                    .collect(),
                items: hero
                    .items
                    .iter()
                    .filter_map(|(group, thing)| Some((group_of(*group)?, thing.to_carried()?)))
                    .collect(),
                levelup,
                health_max: Some(hero.stats[0]),
                experience: Some(Experience {
                    level: hero.level,
                    exp: hero.experience,
                    free_points: hero.free_points,
                    morale: hero.stats[2],
                    morale_max: hero.stats[2],
                }),
                // Слово `+84` узла (= `+68` записи, `{ПСК sub_57B220}` пишет его последним) — звание.
                rank: i32::try_from(hero.word84).ok(),
            },
        ));
    }
    data.hero_records = Some(records);
    report.imported.push("game_logic".to_owned());

    let (grid, grid_note) = load_grid(assets, &level);
    if let Some(note) = grid_note {
        report.notes.push(note);
    }
    let Some(grid) = grid else {
        report
            .notes
            .push("сетка карты не прочитана: тела не перенесены".to_owned());
        return Ok(Imported { data, report });
    };

    // Тела реестра.
    let mut seats: Vec<SaveBody> = Vec::new();
    let mut squad_members: Vec<SaveSquadMember> = Vec::new();
    let mut referenced_cells = BTreeSet::new();
    let mut machine_ammo = Vec::new();
    for body in &bodies {
        let Some(graph) = &body.graph else {
            notes.push(format!("тело {} без объекта показа", body.number));
            continue;
        };
        referenced_cells.insert(graph.cell as usize);
        let (position, heading) = match cells.get(graph.cell as usize) {
            Some(display::Cell::Person(cell)) => (cell.position, cell.heading),
            Some(display::Cell::Vehicle(cell)) => (cell.position, cell.heading),
            _ => {
                notes.push(format!(
                    "тело {} ссылается на пустую ячейку {}",
                    body.number, graph.cell
                ));
                continue;
            }
        };
        let (label, zone, inventory, stock) = match &body.context {
            Some(entities::Context::Human(context)) => (
                context.base.label.clone(),
                context.base.zone.clone(),
                inventory_of(&context.inventory, &mut notes),
                None,
            ),
            Some(entities::Context::Vehicle(context)) => (
                context.base.label.clone(),
                context.base.zone.clone(),
                Inventory::new(),
                None,
            ),
            Some(entities::Context::Trader(context)) => (
                context.label.clone(),
                context.zone.clone(),
                Inventory::new(),
                Some(
                    context
                        .stock
                        .iter()
                        .filter_map(Thing::to_carried)
                        .collect::<Vec<_>>(),
                ),
            ),
            None => (String::new(), String::new(), Inventory::new(), None),
        };
        let placed = PlacedCharacter {
            person: body.name.clone(),
            section: section_of(body.class),
            hex: nearest_hex(&grid, position),
            position,
            facing_degrees: heading.to_degrees(),
            team: team_of(body.word).to_owned(),
            label: label.clone(),
            zone: zone.clone(),
            record: 0,
            items: Vec::new(),
        };
        let mut placement = build_fresh_placement(&placed, &tables, Some(inventory));
        if let Some(subteam) = &body.ai_subteam {
            if subteam != "none" {
                placement.subteam = subteam.clone();
            }
        }
        let person = tables.people.people.get(&body.name);
        let mut crew_count = 0;
        match &body.context {
            Some(entities::Context::Human(context)) => {
                apply_human(&mut placement, context, person, Some(graph));
                if body.word & 0xFF == 4 {
                    squad_members.push(SaveSquadMember {
                        person: body.name.clone(),
                        label: label.clone(),
                        items: GROUPS
                            .iter()
                            .map(|&(group, column)| {
                                (
                                    column.to_owned(),
                                    placement
                                        .inventory
                                        .iter_group(group)
                                        .filter_map(|(_, item)| item.sys_name().map(str::to_owned))
                                        .collect::<Vec<_>>(),
                                )
                            })
                            .collect(),
                        gait: placement.gait,
                        stance: placement.stance,
                        body: Some(body.number as usize),
                    });
                }
            }
            Some(entities::Context::Vehicle(context)) => {
                // Слова машины: здоровье, очки хода, остаток патронов (`sub_518A20`).
                if let Some(health) = placement.health.as_mut() {
                    health.current = (context.words[0] as i32).clamp(0, health.max);
                }
                placement.current_mp = Some(context.words[1] as i32);
                if placement.tech_weapon.is_some() {
                    machine_ammo.push((body.number as usize, context.words[2] as i32));
                }
                crew_count = context.crew.map_or(0, |(count, _)| count);
            }
            _ => {}
        }
        seats.push(SaveBody {
            number: body.number as usize,
            word: body.word,
            placement,
            carrier: None,
            player_aboard: 0,
            crew_count,
            // Пассажиров импорт не сажает (`carrier: None`), водителя тоже: поиск при загрузке никого не найдёт.
            crew_driver: Some(0),
            stock,
            death_strategy: match body.class {
                entities::BodyClass::Human => DeathStrategy::Human,
                entities::BodyClass::Vehicle => DeathStrategy::Vehicle,
                entities::BodyClass::Trader => DeathStrategy::Trader,
            },
        });
    }
    seats.sort_by_key(|seat| seat.number);

    // Трупы: ячейки показа без хозяина с движением «смерть» (бит 0x80).
    let mut corpses = Vec::new();
    for (index, cell) in cells.iter().enumerate() {
        let display::Cell::Person(person) = cell else {
            continue;
        };
        if referenced_cells.contains(&index) || person.motion_mask & 0x80 == 0 {
            continue;
        }
        let info = tables.people.people.get(&person.name);
        // Метка и регион — по записи списка убитых этого имени (счётчик больше нуля).
        let record = data
            .kills
            .as_ref()
            .and_then(|kills| kills.counters.imported_key_for(&person.name));
        let (label, zone) = record.unwrap_or_default();
        corpses.push(SaveCorpse {
            was_number: 0,
            person: person.name.clone(),
            section: Section::People,
            team: match info.map(|info| info.role) {
                Some(PersonRole::Enemy) => "enemy",
                Some(PersonRole::Civilian) => "civilian",
                Some(_) => "player",
                None => "",
            }
            .to_owned(),
            label,
            zone,
            record: 0,
            position: person.position,
            facing_degrees: person.heading.to_degrees(),
            crouching: false,
            held: (person.hand_item != 0 && !person.hand_skin.is_empty()).then(|| {
                carried::Carried::Weapon {
                    weapon: person.hand_skin.clone(),
                    ammo: None,
                    rounds: None,
                }
            }),
            armor: None,
            death_clip: None,
            orphaned: true,
        });
    }
    // Номера трупов без записи: после последнего номера тел, по порядку ячеек.
    let first_number = seats.iter().map(|seat| seat.number).max().unwrap_or(0) + 1;
    for (corpse, number) in corpses.iter_mut().zip(first_number..) {
        corpse.was_number = number;
    }

    // Метки «нарисован для стороны игрока» (байт 3 пяти байт метки тела).
    let mut drawn: Vec<usize> = bodies
        .iter()
        .filter_map(|body| {
            let marker = match &body.context {
                Some(entities::Context::Human(context)) => context.base.marker.as_ref(),
                Some(entities::Context::Vehicle(context)) => context.base.marker.as_ref(),
                _ => None,
            }?;
            (marker.flags[3] != 0).then_some(body.number as usize)
        })
        .collect();
    let hacked: Vec<usize> = bodies
        .iter()
        .filter(|body| body.class == entities::BodyClass::Vehicle && body.word & 0xFF == 4)
        .map(|body| body.number as usize)
        .collect();
    // Чья очередь: первое слово кольца — номер ходящего слота (`sub_556E90`: `*this`, затем семь
    // ячеек); сами стороны пересобирает вход на карту.
    data.turn_current = Some(ring.top as usize);
    // Пулы брошенных камер и щитов, горящая земля: у образцов все три пусты. Непустые раскладки
    // не снимались ни с одного настоящего файла: не выдумываем, а честно говорим.
    for (name, empty) in [
        (
            "logic_camera_pool",
            archive.chunk("logic_camera_pool").map(|bytes| bytes == [0]),
        ),
        (
            "logic_shield_pool",
            archive.chunk("logic_shield_pool").map(|bytes| bytes == [0]),
        ),
        (
            "logic_risk_area",
            archive
                .chunk("logic_risk_area")
                .map(|bytes| bytes == [0xFF; 4]),
        ),
    ] {
        match empty {
            Some(true) => {
                report.imported.push(name.to_owned());
                match name {
                    "logic_camera_pool" => data.thrown_cameras = Some(Vec::new()),
                    "logic_shield_pool" => data.shields = Some(Vec::new()),
                    _ => data.ground_fires = Some(Vec::new()),
                }
            }
            Some(false) => report.notes.push(format!(
                "{name}: не пуст, а раскладка непустого куска не снималась ни с одного настоящего файла, поэтому не перенесён"
            )),
            None => {}
        }
    }
    // Наблюдатель команды игрока: пустой кусок (0 байт) означает «никого не видели» (так у всех образцов).
    match archive.chunk("logic_player_spectator") {
        Some([]) => report.imported.push("logic_player_spectator".to_owned()),
        // До версии 6 метка «нарисован» лежит в этом куске, а не в теле (`sub_585980`).
        Some(bytes) if version < 6 => match chunks::spectator_legacy(bytes) {
            Ok((_, numbers)) => {
                drawn = numbers.into_iter().map(|number| number as usize).collect();
                report.imported.push("logic_player_spectator".to_owned());
            }
            Err(error) => report
                .notes
                .push(format!("logic_player_spectator не разобран: {error}")),
        },
        Some(_) => report.notes.push(
            "logic_player_spectator: не пуст, раскладка непустого куска не снималась, поэтому не перенесён"
                .to_owned(),
        ),
        None => {}
    }
    data.spectator = Some(SaveSpectator {
        ever_seen: Vec::new(),
        drawn,
        enemy_icons: Vec::new(),
    });
    data.hacked_vehicles = Some(hacked);
    data.machine_ammo = (!machine_ammo.is_empty()).then_some(machine_ammo);
    data.squad = Some(SaveSquad {
        members: squad_members,
    });
    data.entities = Some(seats);
    data.corpses = Some(corpses);
    for name in ["logic_entities", "CPOOL"] {
        report.imported.push(name.to_owned());
    }
    report.notes.extend(notes);
    msav::finish_report(&archive, &mut report);
    Ok(Imported { data, report })
}

/// Прочитать сейв любого формата: JSON порта или `.sav` оригинала (переводится целиком, с
/// настоящими таблицами игры). Время записи `.sav` берётся из времени изменения файла.
///
/// # Errors
/// [`SaveError::Io`] — файла нет; [`SaveError::Format`]/[`SaveError::BadMagic`]/
/// [`SaveError::WrongVersion`] — как у [`crate::logic::saves::load_from_file`].
pub fn load_save_file(
    path: impl AsRef<std::path::Path>,
    assets: &Assets,
) -> Result<SaveData, SaveError> {
    let path = path.as_ref();
    let bytes = std::fs::read(path).map_err(SaveError::Io)?;
    if !msav::looks_like_msav(&bytes) {
        return crate::logic::saves::load_from_file(path);
    }
    let mut data = import_original_save(&bytes, assets)?.data;
    if data.header.unix_time == 0 {
        data.header.unix_time = std::fs::metadata(path)
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|moment| moment.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |elapsed| elapsed.as_secs());
    }
    Ok(data)
}
