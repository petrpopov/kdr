//! Помощники инвентаря с ПОБОЧНЫМИ ЭФФЕКТАМИ: тела `sub_5B6A90`, `sub_5B77E0`, `sub_5B7900`,
//! `sub_5B5B70`, `sub_5B79E0` и `sub_5B4510` ({СЕГ} поверх {ПСК} спеки, Hex-Rays-тела из кэша
//! `$KDR_RECON_DIR`).
//!
//! Не чистые предикаты: операции над складом тела, которые движок зовёт ровно в исходных местах
//! машины (`thinkBase`/`thinkAttack`/`thinkWeaponTake`/`thinkPatrol`/`thinkThingTake`), по разу на
//! кадр. Чистая половина — три виртуальных компаратора оружия [`WeaponComparator`] (в движке один
//! vtable-аргумент `sub_5B77E0`/`sub_5B8460`/`sub_5B4510`): `score(candidate) > score(kept)` над
//! парой «оружие + магазин».
//!
//! * `sub_5B3B90` (FixedWeapon): `sub_537FB0(info)` оружия и магазина, а `sub_537FB0` = `*(info + 29)`, dword `+116` = **колонка
//!   `range`** (`dword_7042CC/7042D0` ← `"range"`, см.
//!   [`crate::logic::ai_node::HexComparator::person_range`]); без магазина (`sub_538050(item) == 0`)
//!   только дальность ствола;
//! * `sub_5B36A0` (AssaultWeapon): `*(info + 100)` (`sub_537830` = `lea eax,[ecx+0x64]`),
//!   **`basic_damage`** (`dword_7042AC/7042B0`, как у [`crate::logic::ai_node::AssaultArmament`]);
//! * `sub_5B4090` (PatrolWeapon): сперва `sub_537FF0(предмет, 2)` с прижимом к заряженному магазину
//!   ([`crate::logic::shot::rounds_per_pull`]), при равенстве счёт AssaultWeapon; без магазина первый ключ
//!   0.
//!
//! Сравнение СТРОГОЕ: равный кандидат kept не вытесняет.

use crate::logic::accuracy::FireMode;
use crate::logic::carried::{self, Carried};
use crate::logic::death::{Group, Inventory};
use crate::logic::items::{AmmoInfo, ItemTables, WeaponInfo};
use crate::logic::shot;

/// Какой из трёх виртуальных компараторов оружия ведёт счёт (vtable-аргумент `sub_5B77E0`/`sub_5B8460`/`sub_5B4510`): Fixed `sub_5B3B90` у стационарного листа, Patrol `sub_5B4090` у патрульного, Assault `sub_5B36A0` у штурмового.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeaponComparator {
    /// `sub_5B3B90`: сумма колонок `range` ствола и заряженного патрона.
    Fixed,
    /// `sub_5B36A0`: сумма колонок `basic_damage` ствола и патрона.
    Assault,
    /// `sub_5B4090`: сперва доступные пули режима 2, при равенстве счёт Assault.
    Patrol,
}

/// Счёт предмета-оружия выбранным компаратором (`sub_537FB0`/`sub_537830`/`sub_537FF0` над `Item` и его магазином). Не-оружие даёт `None`, перебор его пропускает.
#[must_use]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
pub fn score(comparator: WeaponComparator, item: &Carried, tables: &ItemTables) -> Option<i32> {
    score_pair(comparator, item, tables).map(|(primary, _)| primary)
}

fn score_pair(
    comparator: WeaponComparator,
    item: &Carried,
    tables: &ItemTables,
) -> Option<(i32, i32)> {
    let Carried::Weapon {
        weapon,
        ammo,
        rounds,
    } = item
    else {
        return None;
    };
    let record = tables.weapons.get(weapon.as_str())?;
    // `sub_538050(item) != 0` — «магазин установлен»; в порту это `ammo: Some(_)` ([`Carried::Weapon`]). Магазин с нечитаемой строкой патрона вклада не даёт.
    let cartridge = ammo.as_deref().and_then(|name| tables.ammunition.get(name));
    let damage = record.basic_damage + cartridge.map_or(0, |c| c.basic_damage);
    Some(match comparator {
        // `sub_5B3B90`: `sub_537FB0(ствол) + sub_537FB0(патрон)`, колонки `range`.
        WeaponComparator::Fixed => (record.range + cartridge.map_or(0, |c| c.range), 0),
        // `sub_5B36A0`: `*(info+100)` ствола и патрона, колонки `basic_damage`.
        WeaponComparator::Assault => (damage, 0),
        // `sub_5B4090`: сперва `sub_537FF0(предмет, 2)`: пули ОДНОГО спуска режима 2, прижатые к заряженному магазину; без магазина 0 (`v2 = *(item+6) == 0 -> return 0`).
        // Ничья решается уроном: тело сравнивает ПАРУ ключей лексикографически (`if (v2 > v3) return true; if (v2 != v3) return false;` и только затем урон); одиночный «сводный» score сломал бы ничью.
        WeaponComparator::Patrol => (
            magazine_rounds(ammo.as_deref(), *rounds, cartridge, record),
            damage,
        ),
    })
}

/// `sub_537FF0(предмет, 2)` числами порта: `min(qty_in_auto_shot, заряжено)`; нет магазина или счётчик не читается — 0.
fn magazine_rounds(
    ammo: Option<&str>,
    rounds: Option<i32>,
    cartridge: Option<&AmmoInfo>,
    record: &WeaponInfo,
) -> i32 {
    let Some(ammo) = ammo else {
        return 0;
    };
    let Some(loaded) = rounds else {
        // `weapon(name, ammo)` без счётчика: такого ряда в данных нет (док [`carried::can_reload`]); `sub_537FF0` прижал бы к магазину, который порт не читает, поэтому честный ответ 0, а не выдуманный максимум.
        return 0;
    };
    // Ключ «доступные пули» жив, только пока счётчик относится к ТОМУ ЖЕ патрону, что назван в паре: расхождение имён — мусор инвентаря, `sub_537FF0` его не чинит.
    if cartridge.is_none_or(|cartridge| cartridge.common.sys_name != ammo) {
        return 0;
    }
    shot::rounds_per_pull(record, FireMode::Autoshot, Some(loaded))
}

/// `prefers(candidate, kept)` всех трёх тел — одно строгое `score(candidate) > score(kept)`. Равенство kept не вытесняет ([`crate::logic::ai_node::pick_best`] держит первый); нечитаемый kept (строки нет в таблице) уступает читаемому кандидату.
#[must_use]
pub fn prefers(
    comparator: WeaponComparator,
    candidate: &Carried,
    kept: &Carried,
    tables: &ItemTables,
) -> bool {
    match (
        score_pair(comparator, candidate, tables),
        score_pair(comparator, kept, tables),
    ) {
        (Some(candidate), Some(kept)) => candidate > kept,
        (Some(_), None) => true,
        (None, _) => false,
    }
}

/// `sub_5B6A90`: «магазин с побочками». Заряжен → `true`; иначе перебор пачек патронов (маска 2): совместимый калибр (`sub_537850` пачки против `sub_537860` ствола; в порту внутри [`carried::reload`]), пачка ≤ ёмкости — перенести ЦЕЛИКОМ, крупнее — РАЗДЕЛИТЬ (фабрика `sub_537C20`, декремент источника `sub_544DC0`).
///
/// Перенос делает [`carried::reload`], тот же проход «целиком/с-разделением/дозарядки той же пачкой», что у кнопки перезарядки; обёртка отвечает вопросом вызывателя (`sub_5B77E0`): «оружие после обслуживания заряжено?». Пустой магазин оригинал снимает и УНИЧТОЖАЕТ (`sub_53BCF0(a2,0)` + destroy) перед загрузкой;
/// в порту магазин — пара `(ammo, rounds)` на стволе, отдельного предмета нет, уничтожать нечего.
pub fn top_up_magazine(
    inventory: &mut Inventory<Carried>,
    tables: &ItemTables,
    weapon_slot: usize,
) -> bool {
    let loaded = match inventory.slot(weapon_slot) {
        Some(Carried::Weapon { rounds, .. }) => rounds.unwrap_or(0),
        _ => return false,
    };
    if loaded > 0 {
        return true;
    }
    carried::reload(inventory, tables, weapon_slot).is_some_and(|done| done.after > 0)
}

/// `sub_5B77E0`: «выбрать пригодное оружие компаратором и взять в руки». Порядок тела:
///
/// 1. склад (группа 8, маска 1, только стволы): каждый КАНДИДАТ дозаряжается [`top_up_magazine`]
///    (побочка вызывателя!), дозаряженный и прошедший компаратор становится лучшим; никого —
///    `false`;
/// 2. активный предмет (`sub_518E40(H, 2047)`) уже лучший → `true` БЕЗ перекладки (сравнение
///    объектов);
/// 3. иначе активный → группа 7 (`sub_516F50(.., 7, ..)`, рюкзак отказать не может), лучший →
///    группа 3.
pub fn equip_best(
    inventory: &mut Inventory<Carried>,
    tables: &ItemTables,
    comparator: WeaponComparator,
) -> bool {
    // Шаг 1: дозарядка и отбор. Слоты собираются ДО мутаций: изъятие опустевшей пачки ([`carried::reload`]) оставляет слот пустым, а не сдвигает соседей.
    let candidates: Vec<usize> = inventory
        .iter_group(Group::Everything)
        .filter_map(|(slot, item)| item.weapon(tables).map(|_| slot))
        .collect();
    let mut best: Option<usize> = None;
    for slot in candidates {
        if !top_up_magazine(inventory, tables, slot) {
            continue;
        }
        let takes_over = match (
            inventory.slot(slot),
            best.and_then(|best| inventory.slot(best)),
        ) {
            (Some(candidate), Some(kept)) => prefers(comparator, candidate, kept, tables),
            (Some(_), None) => true,
            (None, _) => false,
        };
        if takes_over {
            best = Some(slot);
        }
    }
    let Some(best) = best else {
        return false;
    };
    // Шаг 3: активный предмет — слот рук с оружием ([`carried::armed_slot`]); у ИИ-тела флаг быстрого доступа всегда опущен, так что `518E40(.., 2047)` ≙ содержимое рук.
    let active = inventory
        .iter_group(Group::Hands)
        .find_map(|(slot, item)| item.weapon(tables).map(|_| slot));
    if active == Some(best) {
        return true;
    }
    // Шаг 4: активный → рюкзак, лучший → руки, в порядке тела: сперва активный, его слот рук принимает лучший. Страховка перед изъятием: без свободного слота рук движение не начинается (`Inventory::insert` на переполненной группе ПЕРЕДАЁТ предмет CasusImprovisus'у, а не возвращает его).
    move_hands_to_backpack(inventory);
    if !has_free_hands_slot(inventory) {
        return false;
    }
    match inventory.take(best) {
        Some(item) => inventory.insert(Group::Hands, item).is_ok(),
        None => false,
    }
}

/// Есть ли в группе 3 свободный слот: страховка изъятий [`equip_best`]/[`switch_to_grenade`].
fn has_free_hands_slot(inventory: &Inventory<Carried>) -> bool {
    Group::Hands
        .range(inventory.slot_count())
        .any(|slot| inventory.slot(slot).is_none())
}

/// Активный предмет рук → рюкзак (общий хвост шага 4 `sub_5B77E0` и тела `sub_5B7900`).
fn move_hands_to_backpack(inventory: &mut Inventory<Carried>) {
    let hands = inventory
        .iter_group(Group::Hands)
        .map(|(slot, _)| slot)
        .next();
    if let Some(slot) = hands {
        if let Some(item) = inventory.take(slot) {
            // Рюкзак растёт: вставка не отказывает ([`Inventory::insert`]).
            let _ = inventory.insert(Group::Backpack, item);
        }
    }
}

/// `sub_5B7900`: «найти гранату и переключить активный предмет на неё». `false` при пустом переборе (гранат нет); граната уже в руках → `true` без перекладки (`v12+4 != v10+4` не выполнено); иначе активный → рюкзак (7), граната → руки (3).
pub fn switch_to_grenade(inventory: &mut Inventory<Carried>) -> bool {
    let grenade = inventory
        .iter_group(Group::Everything)
        .find_map(|(slot, item)| matches!(item, Carried::Grenade(_)).then_some(slot));
    let Some(grenade) = grenade else {
        return false;
    };
    if inventory
        .iter_group(Group::Hands)
        .any(|(_, item)| matches!(item, Carried::Grenade(_)))
    {
        return true;
    }
    move_hands_to_backpack(inventory);
    if !has_free_hands_slot(inventory) {
        return false;
    }
    match inventory.take(grenade) {
        Some(item) => inventory.insert(Group::Hands, item).is_ok(),
        None => false,
    }
}

/// Убрать гранаты из АКТИВНЫХ рук в рюкзак. Отказ гранатной ветки не должен оставлять гранату
/// активным предметом: `fire` бросает то, что стоит активным (`fire_between`), и хвост
/// `walker_shot` позвал бы его — бесполезная граната ушла бы броском, даже когда годного ствола
/// нет вовсе.
///
/// Возвращает число переложенных.
pub fn stow_hand_grenades(inventory: &mut Inventory<Carried>) -> usize {
    let hands: Vec<usize> = inventory
        .iter_group(Group::Hands)
        .filter_map(|(slot, item)| matches!(item, Carried::Grenade(_)).then_some(slot))
        .collect();
    let mut moved = 0;
    for slot in hands {
        // Копия ДО вставки: `insert` потребляет предмет, а `GroupFull` его не возвращает.
        // Сначала кладём копию, и только успех снимает оригинал из рук: отказавший склад
        // (например, полный рюкзак) не должен стоить гранаты.
        let Some(item) = inventory.slot(slot).cloned() else {
            continue;
        };
        if inventory.insert(Group::Backpack, item).is_ok() {
            inventory.take(slot);
            moved += 1;
        }
    }
    moved
}

/// [`switch_to_grenade`] с ЦЕЛЬЮ: тело берёт только гранату, которая этой цели что-то сделает
/// ([`crate::logic::blast::grenade_affects`] — урон или применимый эффект после правил слотов и
/// сопротивлений). Тело `sub_5B7900` цели не получает и берёт ПЕРВУЮ гранату склада, поэтому
/// штурмовик бросал `police_shock_grenade` (`0 none` + `15 shock`) в робота и тратил её впустую;
/// фильтр стоит здесь, у выбора для атаки, а подбор гранат без цели остаётся прежним.
///
/// Гранату без строки `grenades.txt` атакой не берём: `throw_between` такую не бросает вовсе, и
/// «применимой» она не бывает.
///
/// Граната, уже лежащая в руках, проходит тот же фильтр: бесполезную в руках он меняет на
/// пригодную из рюкзака, а не оставляет (`v12+4 != v10+4` у тела проверяет ЛЮБУЮ гранату).
pub fn switch_to_applicable_grenade(
    inventory: &mut Inventory<Carried>,
    tables: &ItemTables,
    keep: impl Fn(&crate::logic::items::GrenadeInfo) -> bool,
) -> bool {
    let grenade = inventory
        .iter_group(Group::Everything)
        .find_map(|(slot, item)| {
            item.grenade(tables)
                .filter(|grenade| keep(grenade))
                .map(|_| slot)
        });
    let Some(grenade) = grenade else {
        return false;
    };
    // Пригодная граната уже в руках — перекладки нет.
    if Group::Hands
        .range(inventory.slot_count())
        .contains(&grenade)
    {
        return true;
    }
    move_hands_to_backpack(inventory);
    if !has_free_hands_slot(inventory) {
        return false;
    }
    match inventory.take(grenade) {
        Some(item) => inventory.insert(Group::Hands, item).is_ok(),
        None => false,
    }
}

/// `sub_5B5B70`: «запас аптечек, попутно удаляющий опустевшие»: перебор маски 32; экземпляр с исчерпанным зарядом (`charge == Some(0)`) изымается (`sub_51F670` + destroy), первый живой → `true`; перебор пуст → `false`.
///
/// Заряд `None` («не задан ни экземпляром, ни строкой»; тот же случай, на котором `treatment_verdict` отвечает NoMedikit) опустевшим не считается: удалять нечего.
pub fn medikit_reserve(inventory: &mut Inventory<Carried>) -> bool {
    let slots: Vec<usize> = inventory
        .iter_group(Group::Everything)
        .filter_map(|(slot, item)| matches!(item, Carried::Medikit { .. }).then_some(slot))
        .collect();
    let mut live = false;
    for slot in slots {
        let spent = matches!(
            inventory.slot(slot),
            Some(Carried::Medikit {
                charge: Some(0),
                ..
            })
        );
        if spent {
            inventory.take(slot);
        } else {
            live = true;
        }
    }
    live
}

/// `sub_5B79E0`: «переключить активный предмет на аптечку»: первая аптечка перебора маски 32; если активный УЖЕ класса 32, ничего не трогать (`sub_4FB390 == 32 → return`); иначе активный → рюкзак, аптечка → руки. Возвращает, была ли аптечка вообще.
pub fn switch_to_medikit(inventory: &mut Inventory<Carried>) -> bool {
    let medikit = inventory
        .iter_group(Group::Everything)
        .find_map(|(slot, item)| matches!(item, Carried::Medikit { .. }).then_some(slot));
    let Some(medikit) = medikit else {
        return false;
    };
    if inventory
        .iter_group(Group::Hands)
        .any(|(_, item)| matches!(item, Carried::Medikit { .. }))
    {
        return true;
    }
    move_hands_to_backpack(inventory);
    if !has_free_hands_slot(inventory) {
        return false;
    }
    match inventory.take(medikit) {
        Some(item) => inventory.insert(Group::Hands, item).is_ok(),
        None => false,
    }
}

/// `sub_5B4510`: «оставить не более ДВУХ единиц оружия»: лишние изымаются из склада и ВОЗВРАЩАЮТСЯ ВЫЗЫВАТЕЛЮ; у движка они уходят на землю рядом с телом (`sub_53DD60`/`sub_546900`), это дело мира.
///
/// Выбрасываемого выбирает КОМПАРАТОР: пока оружия больше двух, идёт сплав по списку, где кандидат на выброс меняется на очередное оружие ровно тогда, когда то НЕ строго лучше (`(**a2)(a2, i, v10) == 0 → v10 = i`), так что к концу наверху худший.
/// Перед сравнением оба обслуживаются «снять пустой магазин»; в порту магазин-пара на стволе, снимать нечего, операция вырождается.
pub fn normalize_weapons(
    inventory: &mut Inventory<Carried>,
    tables: &ItemTables,
    comparator: WeaponComparator,
) -> Vec<Carried> {
    let mut dropped = Vec::new();
    loop {
        let weapons: Vec<usize> = inventory
            .iter_group(Group::Everything)
            .filter_map(|(slot, item)| item.weapon(tables).map(|_| slot))
            .collect();
        if weapons.len() <= 2 {
            return dropped;
        }
        let mut worst = weapons[0];
        for &slot in &weapons[1..] {
            // Сплав тела: `if (!comp(i, v10)) v10 = i`. Нечитаемый счёт проигрывает читаемому ([`prefers`]).
            let takes_over = match (inventory.slot(slot), inventory.slot(worst)) {
                (Some(candidate), Some(kept)) => !prefers(comparator, candidate, kept, tables),
                (None, _) | (_, None) => true,
            };
            if takes_over {
                worst = slot;
            }
        }
        match inventory.take(worst) {
            Some(item) => dropped.push(item),
            None => return dropped,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::items::{DamageType, ItemCommon};

    fn common(sys_name: &str) -> ItemCommon {
        ItemCommon {
            sys_name: sys_name.to_owned(),
            name: sys_name.to_owned(),
            basic_cost: 0,
            item_model: String::new(),
            item_shader: String::new(),
            item_width: 0,
            item_height: 0,
            description: String::new(),
        }
    }

    fn weapon(sys_name: &str, range: i32, damage: i32, autoshot: i32) -> WeaponInfo {
        WeaponInfo {
            common: common(sys_name),
            weight: 0.0,
            min_rank: 0,
            hold_type: String::new(),
            strength: 0,
            wisdom: 0,
            caliber: 0.4,
            qty_in_aim_shot: 1,
            qty_in_auto_shot: autoshot,
            mp_to_shot: 5,
            mp_to_reload: 10,
            basic_damage: damage,
            additional_damage: 0,
            basic_damage_type: DamageType::None,
            additional_damage_type: DamageType::None,
            range,
            basic_quality: 15,
            basic_accuracy_percent: 0,
            shot_sound: String::new(),
            autoshot_sound: String::new(),
            ammo_load_sound: String::new(),
            hold_model: String::new(),
            flash_effect_name: String::new(),
            barrel: None,
            shell: None,
            max_scatter: 0,
        }
    }

    fn ammo(sys_name: &str, range: i32, damage: i32) -> AmmoInfo {
        AmmoInfo {
            common: common(sys_name),
            caliber: 0.4,
            shells_effect: String::new(),
            basic_damage: damage,
            additional_damage: 0,
            basic_damage_type: DamageType::None,
            additional_damage_type: DamageType::None,
            range,
            falloff_level: 0,
            damage_falloff: 0,
            basic_quality: 30,
            damage_radius: 0.0,
            trace_effect: String::new(),
            hit_effect: String::new(),
        }
    }

    /// `pistol`: range 10 / damage 10 / burst 1; `rifle`: range 40 / damage 8 / burst 3; `zip`: range 1 / damage 1 (явно худший); патрон `bullets` (range 5, damage 5) один на все.
    fn tables() -> ItemTables {
        let mut tables = ItemTables::default();
        tables
            .weapons
            .insert("pistol".to_owned(), weapon("pistol", 10, 10, 1));
        tables
            .weapons
            .insert("rifle".to_owned(), weapon("rifle", 40, 8, 3));
        tables
            .weapons
            .insert("zip".to_owned(), weapon("zip", 1, 1, 1));
        tables
            .ammunition
            .insert("bullets".to_owned(), ammo("bullets", 5, 5));
        tables
    }

    fn gun(name: &str, rounds: Option<i32>) -> Carried {
        Carried::Weapon {
            weapon: name.to_owned(),
            ammo: Some("bullets".to_owned()),
            rounds,
        }
    }

    fn pack(count: i32) -> Carried {
        Carried::Ammo {
            ammo: "bullets".to_owned(),
            count: Some(count),
        }
    }

    fn kit(charge: i32) -> Carried {
        Carried::Medikit {
            equipment: "medic".to_owned(),
            charge: Some(charge),
        }
    }

    fn hands_items(inventory: &Inventory<Carried>) -> Vec<&Carried> {
        inventory.iter_group(Group::Hands).map(|(_, i)| i).collect()
    }

    fn backpack_items(inventory: &Inventory<Carried>) -> Vec<(usize, &Carried)> {
        inventory.iter_group(Group::Backpack).collect()
    }

    // -- компараторы -------------------------------------------------------------

    #[test]
    fn fixed_compares_range_sum_and_assault_damage_sum() {
        let tables = tables();
        let rifle = gun("rifle", Some(15));
        let pistol = gun("pistol", Some(15));
        // range: 40+5 против 10+5; damage: 8+5 против 10+5, направления противоположны.
        assert!(prefers(WeaponComparator::Fixed, &rifle, &pistol, &tables));
        assert!(!prefers(WeaponComparator::Fixed, &pistol, &rifle, &tables));
        assert!(prefers(WeaponComparator::Assault, &pistol, &rifle, &tables));
        assert!(!prefers(
            WeaponComparator::Assault,
            &rifle,
            &pistol,
            &tables
        ));
    }

    #[test]
    fn equality_never_displaces_kept_and_a_missing_magazine_counts_alone() {
        let mut tables = tables();
        tables
            .weapons
            .insert("twin".to_owned(), weapon("twin", 10, 10, 1));
        let a = gun("twin", Some(7));
        let b = gun("twin", Some(7));
        assert!(!prefers(WeaponComparator::Fixed, &a, &b, &tables), "ничья");
        // Магазина нет: дальность патрона не прибавляется.
        let bare = Carried::Weapon {
            weapon: "pistol".to_owned(),
            ammo: None,
            rounds: None,
        };
        let loaded = gun("pistol", Some(5));
        assert_eq!(score(WeaponComparator::Fixed, &bare, &tables), Some(10));
        assert_eq!(score(WeaponComparator::Fixed, &loaded, &tables), Some(15));
    }

    #[test]
    fn patrol_first_key_is_available_autoshot_bullets_then_damage() {
        let base = tables();
        // rifle: очередь 3 из 15 заряженных → ключ 3; pistol: 1 → ключ 1.
        let rifle = gun("rifle", Some(15));
        let pistol = gun("pistol", Some(15));
        assert!(prefers(WeaponComparator::Patrol, &rifle, &pistol, &base));
        // При равном ключе (1:1) решает damage: 50 против 10.
        let mut heavy_tables = tables();
        heavy_tables
            .weapons
            .insert("heavy".to_owned(), weapon("heavy", 10, 50, 1));
        let heavy = gun("heavy", Some(9));
        assert!(prefers(
            WeaponComparator::Patrol,
            &heavy,
            &pistol,
            &heavy_tables
        ));
        // Пустой магазин: первый ключ 0 проигрывает pistol (1) при любом уроне: тело сравнивает пару ключей лексикографически.
        let dry_rifle = gun("rifle", Some(0));
        assert!(!prefers(
            WeaponComparator::Patrol,
            &dry_rifle,
            &pistol,
            &base
        ));
        assert!(prefers(
            WeaponComparator::Patrol,
            &pistol,
            &dry_rifle,
            &base
        ));
    }

    // -- 5B6A90 ------------------------------------------------------------------

    #[test]
    fn a_loaded_magazine_answers_true_without_touching_anything() {
        let tables = tables();
        let mut inventory = Inventory::new();
        let slot = inventory
            .insert(Group::Hands, gun("rifle", Some(9)))
            .expect("hands");
        assert!(top_up_magazine(&mut inventory, &tables, slot));
        assert_eq!(
            inventory.slot(slot),
            Some(&gun("rifle", Some(9))),
            "заряжен — тело выходит сразу"
        );
    }

    #[test]
    fn an_empty_magazine_is_refilled_whole_and_by_splitting() {
        let tables = tables();
        // Целиком: пачка 12 ≤ ёмкости 15, уходит в магазин вся (слот 22 освободился).
        let mut inventory = Inventory::new();
        let slot = inventory
            .insert(Group::Hands, gun("rifle", Some(0)))
            .expect("hands");
        let pack_slot = inventory.insert(Group::Backpack, pack(12)).expect("pack");
        assert!(top_up_magazine(&mut inventory, &tables, slot));
        assert_eq!(inventory.slot(slot), Some(&gun("rifle", Some(12))));
        assert_eq!(inventory.slot(pack_slot), None, "пачка изъята из рюкзака");

        // С разделением: пачка 40 > ёмкости 15: 15 в магазин, 25 остаётся в пачке.
        let mut inventory = Inventory::new();
        let slot = inventory
            .insert(Group::Hands, gun("rifle", Some(0)))
            .expect("hands");
        let pack_slot = inventory.insert(Group::Backpack, pack(40)).expect("pack");
        assert!(top_up_magazine(&mut inventory, &tables, slot));
        assert_eq!(inventory.slot(slot), Some(&gun("rifle", Some(15))));
        assert_eq!(
            inventory.slot(pack_slot),
            Some(&pack(25)),
            "остаток пачки на месте"
        );
    }

    #[test]
    fn nothing_compatible_answers_false() {
        let tables = tables();
        let mut inventory = Inventory::new();
        let slot = inventory
            .insert(Group::Hands, gun("rifle", Some(0)))
            .expect("hands");
        assert!(!top_up_magazine(&mut inventory, &tables, slot));
    }

    // -- 5B77E0 ------------------------------------------------------------------

    #[test]
    fn equip_best_top_ups_every_candidate_then_swaps_the_best_into_the_hands() {
        let tables = tables();
        let mut inventory = Inventory::new();
        inventory
            .insert(Group::Hands, gun("pistol", Some(0)))
            .expect("hands");
        let rifle_slot = inventory
            .insert(Group::Backpack, gun("rifle", Some(0)))
            .expect("backpack");
        inventory.insert(Group::Backpack, pack(30)).expect("pack");

        assert!(equip_best(&mut inventory, &tables, WeaponComparator::Fixed));
        // Дозарядка-побочка: ОБА ствола обслужены (по 15), лучший (rifle, 40+5) в руках.
        assert_eq!(hands_items(&inventory), vec![&gun("rifle", Some(15))]);
        assert!(
            backpack_items(&inventory)
                .iter()
                .any(|(_, item)| *item == &gun("pistol", Some(15))),
            "пистолет в рюкзаке и дозаряжен перед сравнением"
        );
        assert!(
            backpack_items(&inventory)
                .iter()
                .any(|(_, item)| *item == &gun("pistol", Some(15))),
            "пистолет в рюкзаке и дозаряжен перед сравнением"
        );
        assert!(
            inventory.slot(rifle_slot).is_none(),
            "rifle забран из рюкзака в руки"
        );
    }

    #[test]
    fn the_best_already_in_hands_answers_true_without_reslotting() {
        let tables = tables();
        let mut inventory = Inventory::new();
        let rifle_slot = inventory
            .insert(Group::Hands, gun("rifle", Some(4)))
            .expect("hands");
        let pistol_slot = inventory
            .insert(Group::Backpack, gun("pistol", Some(9)))
            .expect("backpack");
        assert!(equip_best(&mut inventory, &tables, WeaponComparator::Fixed));
        assert_eq!(hands_items(&inventory), vec![&gun("rifle", Some(4))]);
        assert!(inventory.slot(rifle_slot).is_some());
        assert!(inventory.slot(pistol_slot).is_some(), "перекладки нет");
    }

    #[test]
    fn no_usable_weapon_answers_false() {
        let tables = tables();
        let mut inventory = Inventory::new();
        inventory.insert(Group::Hands, kit(3)).expect("hands");
        assert!(!equip_best(
            &mut inventory,
            &tables,
            WeaponComparator::Fixed
        ));
    }

    // -- 5B7900 / 5B79E0 ---------------------------------------------------------

    #[test]
    fn grenade_switch_moves_the_hands_gun_to_the_backpack() {
        let mut inventory = Inventory::new();
        inventory
            .insert(Group::Hands, gun("pistol", Some(9)))
            .expect("hands");
        let grenade_slot = inventory
            .insert(Group::Backpack, Carried::Grenade("frag".to_owned()))
            .expect("backpack");
        assert!(switch_to_grenade(&mut inventory));
        assert_eq!(
            hands_items(&inventory),
            vec![&Carried::Grenade("frag".to_owned())]
        );
        assert!(
            backpack_items(&inventory)
                .iter()
                .any(|(_, item)| *item == &gun("pistol", Some(9))),
            "ствол в рюкзаке"
        );
        assert!(inventory.slot(grenade_slot).is_none());
    }

    // -- выбор гранаты ДЛЯ ЦЕЛИ ------------------------------------------------

    fn grenade_row(
        sys_name: &str,
        basic_damage: i32,
        basic_type: DamageType,
        additional_damage: i32,
        additional_type: DamageType,
    ) -> crate::logic::items::GrenadeInfo {
        crate::logic::items::GrenadeInfo {
            common: common(sys_name),
            range: 5,
            basic_damage,
            basic_damage_type: basic_type,
            additional_damage,
            additional_damage_type: additional_type,
            ..crate::logic::items::GrenadeInfo::default()
        }
    }

    fn robot() -> impl Fn(&crate::logic::items::GrenadeInfo) -> bool {
        |grenade| crate::logic::blast::grenade_affects(grenade, true, Default::default())
    }

    #[test]
    fn the_grenade_that_hurts_the_target_wins_over_the_first_in_the_backpack() {
        let mut tables = tables();
        // `sub_5B7900` берёт первую гранату склада; шок технике не доставляется, ударная бьёт.
        tables.grenades.insert(
            "dud".to_owned(),
            grenade_row("dud", 0, DamageType::None, 15, DamageType::Shock),
        );
        tables.grenades.insert(
            "real".to_owned(),
            grenade_row("real", 90, DamageType::Strike, 0, DamageType::None),
        );
        let mut inventory = Inventory::new();
        inventory
            .insert(Group::Hands, gun("pistol", Some(9)))
            .expect("hands");
        inventory
            .insert(Group::Backpack, Carried::Grenade("dud".to_owned()))
            .expect("backpack");
        inventory
            .insert(Group::Backpack, Carried::Grenade("real".to_owned()))
            .expect("backpack");

        assert!(switch_to_applicable_grenade(
            &mut inventory,
            &tables,
            robot()
        ));
        assert_eq!(
            hands_items(&inventory),
            vec![&Carried::Grenade("real".to_owned())],
            "бесполезная пропущена, пригодная в руках"
        );
        assert!(
            backpack_items(&inventory)
                .iter()
                .any(|(_, item)| *item == &Carried::Grenade("dud".to_owned())),
            "бесполезная осталась в рюкзаке"
        );
    }

    #[test]
    fn no_applicable_grenade_leaves_the_hands_alone() {
        let mut tables = tables();
        tables.grenades.insert(
            "dud".to_owned(),
            grenade_row("dud", 0, DamageType::None, 15, DamageType::Shock),
        );
        let mut inventory = Inventory::new();
        inventory
            .insert(Group::Hands, gun("pistol", Some(9)))
            .expect("hands");
        inventory
            .insert(Group::Backpack, Carried::Grenade("dud".to_owned()))
            .expect("backpack");
        assert!(!switch_to_applicable_grenade(
            &mut inventory,
            &tables,
            robot()
        ));
        assert_eq!(hands_items(&inventory), vec![&gun("pistol", Some(9))]);
        assert!(
            backpack_items(&inventory)
                .iter()
                .any(|(_, item)| *item == &Carried::Grenade("dud".to_owned())),
            "бесполезная на месте"
        );
    }

    #[test]
    fn an_applicable_grenade_already_in_the_hands_stays_there() {
        let mut tables = tables();
        tables.grenades.insert(
            "real".to_owned(),
            grenade_row("real", 90, DamageType::Strike, 0, DamageType::None),
        );
        let mut inventory = Inventory::new();
        inventory
            .insert(Group::Hands, Carried::Grenade("real".to_owned()))
            .expect("hands");
        assert!(switch_to_applicable_grenade(
            &mut inventory,
            &tables,
            robot()
        ));
        assert_eq!(
            hands_items(&inventory),
            vec![&Carried::Grenade("real".to_owned())],
            "перекладки нет"
        );
    }

    #[test]
    fn stowing_a_grenade_never_loses_it_when_the_backpack_is_packed() {
        let mut inventory = Inventory::new();
        inventory
            .insert(Group::Hands, Carried::Grenade("frag".to_owned()))
            .expect("hands");
        // Рюкзак набит до отказа: у порта он растёт, поэтому «полный» — текущая длина.
        for _ in 0..512 {
            inventory
                .insert(Group::Backpack, pack(1))
                .expect("backpack");
        }
        let before = inventory.iter_items().count();
        assert_eq!(stow_hand_grenades(&mut inventory), 1);
        assert_eq!(
            inventory.iter_items().count(),
            before,
            "предмет не потерян: столько же, сколько было"
        );
        assert!(
            !inventory
                .iter_group(Group::Hands)
                .any(|(_, item)| matches!(item, Carried::Grenade(_))),
            "руки свободны"
        );
        assert!(
            inventory
                .iter_items()
                .any(|(_, item)| *item == Carried::Grenade("frag".to_owned())),
            "граната в рюкзаке"
        );
    }

    #[test]
    fn an_unbacked_grenade_name_is_not_a_grenade_for_an_attack() {
        let tables = tables();
        let mut inventory = Inventory::new();
        inventory
            .insert(Group::Backpack, Carried::Grenade("mod_only".to_owned()))
            .expect("backpack");
        assert!(
            !switch_to_applicable_grenade(&mut inventory, &tables, |_| true),
            "строки grenades.txt нет — броском не станет"
        );
        // Без цели прежнее тело берёт ЛЮБУЮ гранату, даже без строки таблицы.
        assert!(switch_to_grenade(&mut inventory));
        assert_eq!(
            hands_items(&inventory),
            vec![&Carried::Grenade("mod_only".to_owned())]
        );
    }

    #[test]
    fn grenade_switch_without_grenades_answers_false() {
        let mut inventory = Inventory::new();
        inventory
            .insert(Group::Hands, gun("pistol", Some(9)))
            .expect("hands");
        assert!(!switch_to_grenade(&mut inventory));
        assert_eq!(hands_items(&inventory), vec![&gun("pistol", Some(9))]);
    }

    #[test]
    fn medikit_switch_keeps_a_medikit_already_in_the_hands() {
        let mut inventory = Inventory::new();
        inventory.insert(Group::Hands, kit(3)).expect("hands");
        inventory.insert(Group::Backpack, kit(3)).expect("backpack");
        assert!(switch_to_medikit(&mut inventory));
        assert_eq!(hands_items(&inventory), vec![&kit(3)], "перекладки нет");
    }

    // -- 5B5B70 ------------------------------------------------------------------

    #[test]
    fn medikit_reserve_removes_emptied_kits_and_answers_whether_a_live_one_remains() {
        let mut inventory = Inventory::new();
        inventory.insert(Group::Backpack, kit(0)).expect("backpack");
        assert!(
            !medikit_reserve(&mut inventory),
            "единственная аптечка пуста и удалена"
        );
        assert!(
            !inventory
                .iter_group(Group::Everything)
                .any(|(_, item)| matches!(item, Carried::Medikit { .. })),
            "пустышка изъята из склада"
        );

        inventory.insert(Group::Backpack, kit(6)).expect("backpack");
        assert!(medikit_reserve(&mut inventory));
    }

    // -- 5B4510 ------------------------------------------------------------------

    #[test]
    fn normalize_keeps_the_two_best_and_drops_the_rest() {
        let tables = tables();
        let mut inventory = Inventory::new();
        inventory
            .insert(Group::Hands, gun("pistol", Some(9)))
            .expect("hands");
        inventory
            .insert(Group::Backpack, gun("rifle", Some(9)))
            .expect("bp");
        inventory
            .insert(Group::Backpack, gun("zip", Some(5)))
            .expect("bp");

        let dropped = normalize_weapons(&mut inventory, &tables, WeaponComparator::Fixed);
        assert_eq!(dropped, vec![gun("zip", Some(5))], "худший выкинут");
        assert_eq!(
            inventory
                .iter_group(Group::Everything)
                .filter(|(_, item)| item.weapon(&tables).is_some())
                .count(),
            2
        );
    }

    #[test]
    fn normalize_with_two_or_fewer_weapons_drops_nothing() {
        let tables = tables();
        let mut inventory = Inventory::new();
        inventory
            .insert(Group::Hands, gun("pistol", Some(9)))
            .expect("hands");
        inventory
            .insert(Group::Backpack, gun("rifle", Some(9)))
            .expect("bp");
        assert!(normalize_weapons(&mut inventory, &tables, WeaponComparator::Fixed).is_empty());
    }
}
