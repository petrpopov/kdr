//! Высадка отряда и перенос техники с прошлой карты; восстановление прибывших по сейву.

use super::*;

/// Приехавший отряд занимает клетки ДО прохода расстановки; генератор тот же, что уйдёт в расстановку.
pub(super) fn land_arrived_squad(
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
pub(super) fn land_carried_vehicles(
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
pub(super) fn landing_hexes_of(grid: &Grid, incoming: &Incoming) -> Vec<usize> {
    incoming
        .landing_point
        .map(|point| CrossingPoints::from_grid(grid).hexes(point).to_vec())
        .unwrap_or_default()
}

/// Реестр уровня начинается ДО прохода расстановки, отряд в нём первым; имена для правила «не ставить тиммейта» снимаются с этого обхода.
pub(super) fn register_landed_squad(
    landed: &[PlacedCharacter],
) -> (registry::Registry<usize>, Vec<String>) {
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

/// Поза (походка + стойка) приехавшего отряда и индексы его тел в списке мест.
pub(super) fn arrived_squad_slots(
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
        // Тот же фильтр, которым отряд отбирается на другом конце переезда (`GameScene::squad_body_indices`, `Squad::form`): при живом `incoming` это приземлившиеся тела, за ними вступившие из таблицы карты — тот же порядок, что `Squad::members`.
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
pub(super) fn restore_arrived_placements(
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
pub(super) fn restore_carried_vehicles(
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
pub(super) fn restore_arrived_stances(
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
pub(super) fn squad_body_links(
    incoming: Option<&Incoming>,
    registry: &registry::Registry<Body>,
    squad_bodies: &[usize],
    placed_bodies: &[PlacedCharacter],
    squad_landed: usize,
    joined_from_table: &[usize],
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
        // Приехавший отряд: член `i` — тело `landed[i]`, проход `i`; членам без клеток (`landed` короче) тела нет. За ними — вступившие из таблицы карты, в порядке `Squad::join_from_table`.
        Some(value) => (0..value.squad.members.len())
            .map(|index| (index < squad_landed).then_some(index))
            .chain(joined_from_table.iter().copied().map(Some))
            .collect(),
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

/// Вторая половина восстановления позы: ПОХОДКА, только после цикла видов, потому что её вето читает `can_run`.
pub(super) fn restore_arrived_gaits(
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
