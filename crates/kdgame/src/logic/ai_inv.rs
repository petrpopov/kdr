//! KDR-131 волна B: помощники инвентаря с ПОБОЧНЫМИ ЭФФЕКТАМИ — тела `sub_5B6A90`,
//! `sub_5B77E0`, `sub_5B7900`, `sub_5B5B70`, `sub_5B79E0` и `sub_5B4510` (аудит
//! `2026-09-11-recon-contracts.md` §7.2 + Hex-Rays-тела из кэша `~/.cache/kdr-recon`,
//! уровень [СЕГ] поверх [ПСК] спеки 2026-09-19 §3).
//!
//! Это НЕ чистые предикаты: каждый переносит операции над складом тела, которые движок
//! вызывает ровно в исходных местах машины (`thinkBase`/`thinkAttack`/`thinkWeaponTake`/
//! `thinkPatrol`/`thinkThingTake`), по одному разу на кадр. Чистая половина волны B —
//! три ВИРТУАЛЬНЫХ компаратора оружия — живёт здесь же: [`WeaponComparator`], потому что
//! у движка они передаются в `sub_5B77E0`/`sub_5B8460`/`sub_5B4510` одним vtable-аргументом.
//!
//! # Как тела дочитаны (и что это закрыло)
//!
//! Три компаратора — одна и та же форма `score(candidate) > score(kept)` над парой
//! «оружие + его магазин», различие только в колонке score:
//!
//! * `sub_5B3B90` (FixedWeapon) — `sub_537FB0(info)` оружия и магазина, а `sub_537FB0` —
//!   `*(info + 29)`, т.е. dword `+116` = **колонка `range`** (доказано в
//!   [`super::ai_node::HexComparator::person_range`]: `dword_7042CC/7042D0` ← `"range"`).
//!   Отсутствующий магазин (`sub_538050(item) == 0`) даёт только дальность ствола;
//! * `sub_5B36A0` (AssaultWeapon) — `*(info + 100)` (`sub_537830` = `lea eax,[ecx+0x64]`) —
//!   **колонка `basic_damage`** (та же пара индексов `dword_7042AC/7042B0`, что у
//!   [`super::ai_node::AssaultArmament`]); тоже «ствол + магазин»;
//! * `sub_5B4090` (PatrolWeapon) — сперва `sub_537FF0(предмет, 2)` с прижимом к заряженному
//!   магазину (в порту [`super::shot::rounds_per_pull`]), при равенстве — счёт AssaultWeapon.
//!   Предмет без магазина отвечает первым ключом 0 и падает на damage.
//!
//! У всех трёх сравнение СТРОГОЕ: равный кандидат kept не вытесняет.

use super::accuracy::FireMode;
use super::carried::{self, Carried};
use super::death::{Group, Inventory};
use super::items::{AmmoInfo, ItemTables, WeaponInfo};
use super::shot;

/// Какой из трёх виртуальных компараторов оружия вести счёт — vtable-аргумент
/// `sub_5B77E0`/`sub_5B8460`/`sub_5B4510`: Fixed `sub_5B3B90` у стационарного листа,
/// Patrol `sub_5B4090` у патрульного, Assault `sub_5B36A0` у штурмового.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeaponComparator {
    /// `sub_5B3B90` — сумма колонок `range` ствола и заряженного патрона.
    Fixed,
    /// `sub_5B36A0` — сумма колонок `basic_damage` ствола и патрона.
    Assault,
    /// `sub_5B4090` — сперва доступные пули режима 2, при равенстве — счёт Assault.
    Patrol,
}

/// Счёт предмета-оружия выбранным компаратором — `sub_537FB0`/`sub_537830`/`sub_537FF0`
/// над `Item` и его магазином. Предмет не-оружие даёт `None` (перебор его пропускает).
#[must_use]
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
    // `sub_538050(item) != 0` — «магазин установлен»; в порту это пара `ammo: Some(_)`
    // ([`Carried::Weapon`]). Магазин с нечитаемой строкой патрона вклада не даёт.
    let cartridge = ammo.as_deref().and_then(|name| tables.ammunition.get(name));
    let damage = record.basic_damage + cartridge.map_or(0, |c| c.basic_damage);
    Some(match comparator {
        // `sub_5B3B90`: `sub_537FB0(ствол) + sub_537FB0(патрон)` — колонки `range`.
        WeaponComparator::Fixed => (record.range + cartridge.map_or(0, |c| c.range), 0),
        // `sub_5B36A0`: `*(info+100)` ствола и патрона — колонки `basic_damage`.
        WeaponComparator::Assault => (damage, 0),
        // `sub_5B4090`: сперва `sub_537FF0(предмет, 2)` — пули ОДНОГО спуска режима 2,
        // прижатые к заряженному магазину; предмет без магазина отвечает 0
        // (`v2 = *(item+6) == 0 -> return 0`). Ничья — урон: тело сравнивает ПАРУ
        // ключей лексикографически (`if (v2 > v3) return true; if (v2 != v3) return
        // false;` и только затем урон), одиночный «сводный» score сломал бы ничью.
        WeaponComparator::Patrol => (
            magazine_rounds(ammo.as_deref(), *rounds, cartridge, record),
            damage,
        ),
    })
}

/// `sub_537FF0(предмет, 2)` портовыми числами: `min(qty_in_auto_shot, заряжено)`;
/// магазина нет или счётчик не читается — 0.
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
        // Спеллинг `weapon(name, ammo)` без счётчика: такого ряда в шипнутых данных нет
        // (см. доку [`carried::can_reload`]) — `sub_537FF0` прижал бы к магазину, который
        // у порта не читается; честный ответ — 0, а не выдуманный максимум.
        return 0;
    };
    // Ключ «доступные пули» жив, только пока счётчик относится к ТОМУ ЖЕ патрону, что
    // назван в паре: расхождение имён — мусор инвентаря, `sub_537FF0` его не чинит.
    if cartridge.map_or(true, |cartridge| cartridge.common.sys_name != ammo) {
        return 0;
    }
    shot::rounds_per_pull(record, FireMode::Autoshot, Some(loaded))
}

/// `prefers(candidate, kept)` всех трёх тел — одно и то же строгое `score(candidate) > score(kept)`.
/// Равенство kept не вытесняет ([`super::ai_node::pick_best`] держит первый элемент);
/// нечитаемый kept (строки нет в таблице) уступает читаемому кандидату.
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

/// `sub_5B6A90` — «магазин с побочками»: заряжен → `true`; иначе перебор пачек патронов
/// (маска 2): совместимый калибр (`sub_537850` пачки против `sub_537860` ствола — в порту
/// совместимость живёт внутри [`carried::reload`]), пачка ≤ ёмкости → перенести ЦЕЛИКОМ,
/// крупнее → РАЗДЕЛИТЬ (фабрика `sub_537C20`, декремент источника `sub_544DC0`).
///
/// Перенос делает [`carried::reload`] — тот же проход «целиком/с-разделением/дозарядки
/// той же пачкой», что у кнопки перезарядки; эта обёртка отвечает вопросом вызывателя
/// (`sub_5B77E0`): «оружие после обслуживания заряжено?». Пустой магазин оригинал снимает
/// и УНИЧТОЖАЕТ (`sub_53BCF0(a2,0)` + destroy) перед загрузкой; в порту магазин — пара
/// `(ammo, rounds)` на стволе, отдельного предмета нет, уничтожать нечего.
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

/// `sub_5B77E0` — «выбрать пригодное оружие компаратором и взять в руки».
///
/// Порядок тела, сохранённый целиком:
///
/// 1. перебор склада (группа 8, маска 1 — только стволы): каждый КАНДИДАТ дозаряжается
///    [`top_up_magazine`] (побочка вызывателя!), и дозаряженный, прошедший компаратор,
///    становится лучшим;
/// 2. никого — `false`;
/// 3. активный предмет (`sub_518E40(H, 2047)`) — уже лучший → `true` БЕЗ перекладки
///    (`v11+4 == v6+4` — сравнение объектов);
/// 4. активный → группа 7 (`sub_516F50(.., 7, ..)` — рюкзак, он растёт и отказать не может),
///    лучший → группа 3 (руки; освободившийся слот рук его принимает).
///
/// Возвращает `true`, когда в руках оказалось пригодное оружие.
pub fn equip_best(
    inventory: &mut Inventory<Carried>,
    tables: &ItemTables,
    comparator: WeaponComparator,
) -> bool {
    // Шаг 1: дозарядка и отбор. Слоты собираются ДО мутаций — изъятие опустевшей пачки
    // ([`carried::reload`]) оставляет слот пустым, а не сдвигает соседей.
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
    // Шаг 3: активный предмет — слот рук с оружием ([`carried::armed_slot`]); у ИИ-тела
    // флаг быстрого доступа всегда опущен, так что 518E40(.., 2047) ≙ содержимое рук.
    let active = inventory
        .iter_group(Group::Hands)
        .find_map(|(slot, item)| item.weapon(tables).map(|_| slot));
    if active == Some(best) {
        return true;
    }
    // Шаг 4: активный → рюкзак, лучший → руки. Порядок изъятий — как у тела: сперва
    // активный, его слот рук принимает лучший. Страховка перед изъятием: без свободного
    // слота рук движение не начинается (`Inventory::insert` на переполненной группе
    // ПЕРЕДАЁТ предмет CasusImprovisus'у, а не возвращает его).
    move_hands_to_backpack(inventory);
    if !has_free_hands_slot(inventory) {
        return false;
    }
    match inventory.take(best) {
        Some(item) => inventory.insert(Group::Hands, item).is_ok(),
        None => false,
    }
}

/// Есть ли в группе 3 свободный слот — страховка изъятий [`equip_best`]/[`switch_to_grenade`].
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
            // Рюкзак растёт — вставка не отказывает (см. [`Inventory::insert`]).
            let _ = inventory.insert(Group::Backpack, item);
        }
    }
}

/// `sub_5B7900` — «найти гранату и переключить активный предмет на неё». `false` при
/// пустом переборе (гранат нет); граната уже в руках → `true` без перекладки
/// (`v12+4 != v10+4` не выполнено); иначе активный → рюкзак (7), граната → руки (3).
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

/// `sub_5B5B70` — «запас аптечек, попутно удаляющий опустевшие»: перебор маски 32;
/// экземпляр с исчерпанным зарядом (`charge == Some(0)`) изымается (`sub_51F670` +
/// destroy), первый живой → `true`; перебор пуст → `false`.
///
/// Заряд `None` («не задан ни экземпляром, ни строкой» — тот же случай, на котором
/// `treatment_verdict` отвечает NoMedikit) опустевшим не считается: удалять нечего.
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

/// `sub_5B79E0` — «переключить активный предмет на аптечку»: первая аптечка перебора
/// маски 32; если активный УЖЕ класса 32 — ничего не трогать (`sub_4FB390 == 32 →
/// return`); иначе активный → рюкзак, аптечка → руки. Возвращает, была ли аптечка вообще.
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

/// `sub_5B4510` — «оставить не более ДВУХ единиц оружия»: лишние изымаются из склада и
/// ВОЗВРАЩАЮТСЯ ВЫЗЫВАТЕЛЮ — у движка они уходят на землю рядом с телом (`sub_53DD60`/
/// `sub_546900`), что делает мир.
///
/// Выбрасываемый выбирает КОМПАРАТОР: пока оружия больше двух, идёт сплав по списку, где
/// текущий кандидат на выброс меняется на очередное оружие ровно тогда, когда то НЕ
/// строго лучше (`(**a2)(a2, i, v10) == 0 → v10 = i`) — к концу сплава наверху оказывается
/// худший. Перед сравнением оба претендента обслуживаются «снять пустой магазин» — в
/// порту магазин-пара на стволе, снимать нечего, операция вырождается.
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
            // Сплав тела: `if (!comp(i, v10)) v10 = i`. Нечитаемый счёт проигрывает
            // читаемому — см. [`prefers`].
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

    /// `pistol`: range 10 / damage 10 / burst 1; `rifle`: range 40 / damage 8 / burst 3;
    /// `zip`: range 1 / damage 1 — явно худший; патрон `bullets` (range 5, damage 5)
    /// один на все.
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
        // range: 40+5 против 10+5; damage: 8+5 против 10+5 — направления противоположны.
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
        // «null-магазин даёт только оружие»: дальность патрона не прибавляется.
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
        // Пустой магазин: первый ключ 0 → проигрывает pistol (1) при любом уроне —
        // тело сравнивает пару ключей лексикографически.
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
        // Целиком: пачка 12 ≤ ёмкости 15 — уходит в магазин вся (слот 22 освободился).
        let mut inventory = Inventory::new();
        let slot = inventory
            .insert(Group::Hands, gun("rifle", Some(0)))
            .expect("hands");
        let pack_slot = inventory.insert(Group::Backpack, pack(12)).expect("pack");
        assert!(top_up_magazine(&mut inventory, &tables, slot));
        assert_eq!(inventory.slot(slot), Some(&gun("rifle", Some(12))));
        assert_eq!(inventory.slot(pack_slot), None, "пачка изъята из рюкзака");

        // С разделением: пачка 40 > ёмкости 15 — 15 в магазин, 25 остаётся в пачке.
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
        let pistol_slot = inventory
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
