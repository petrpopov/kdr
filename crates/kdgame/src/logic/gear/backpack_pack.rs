//! YOLO «автосортировка»: плотная укладка рюкзака и карманов и склейка одинаковых обойм. У оригинала такого нет ({ОТСТ решение владельца}).
//!
//! Раскладку экрана оригинал считает сам при каждом открытии (`SlotStrategy::Fill`, `sub_5B2190`): предметы группы по порядку слотов, четырьмя проходами по типам ([`crate::logic::slot_view`]), каждый — в первое свободное место ([`Grid::place`]); что не влезло, падает на землю. Поэтому укладка здесь — не координаты, а ПОРЯДОК слотов группы: найденный порядок переписывается в [`Inventory`], и обычная раскладка сама кладёт предметы плотно, в том числе после закрытия и нового открытия экрана. Принимается только порядок, при котором раскладка вмещает все предметы, — значит, укладка никогда не роняет вещь на землю.
//!
//! Склейка обойм — те же правила, что у ручной (`sub_5B2F50`, [`crate::logic::slots::merge_stacks`]): только патроны одного имени и не больше ёмкости пачки ([`crate::logic::items::AmmoInfo::stack_cap`]).

use crate::logic::carried::Carried;
use crate::logic::death::{Group, Inventory};
use crate::logic::items::ItemTables;
use crate::logic::slot_view::kind_bucket;
use crate::logic::slots::{self, Capacity, Grid, SlotDef};

/// Ключ порядка внутри прохода по размеру предмета `(ширина, высота)`.
type SortKey = fn((i32, i32)) -> (i32, i32);

/// Сколько укладок перебрать, если простые порядки не подошли: рюкзак невелик, но перебор растёт быстро, а ответ нужен в тот же кадр.
const SEARCH_BUDGET: usize = 200_000;

/// Склеить одноимённые пачки патронов: каждая пачка доливается из следующих за ней до ёмкости, опустевшие убираются. Первые по списку пачки полнеют первыми — вызывающий ставит в начало то, что должно остаться полным (карманы перед рюкзаком). Ответ — изменилось ли что-нибудь.
pub fn merge_ammo(items: &mut Vec<Carried>, tables: &ItemTables) -> bool {
    let changed = top_up_stacks(items.iter_mut().collect(), tables);
    items.retain(|item| !is_empty_stack(item));
    changed
}

/// Пачка, из которой склейка вылила всё.
fn is_empty_stack(item: &Carried) -> bool {
    matches!(item, Carried::Ammo { count: Some(0), .. })
}

/// Долить каждую неполную пачку из следующих одноимённых; пустые остаются на месте (убирает вызывающий).
fn top_up_stacks(mut items: Vec<&mut Carried>, tables: &ItemTables) -> bool {
    let mut changed = false;
    for target in 0..items.len() {
        let cap = items[target]
            .ammo(tables)
            .map_or(0, |info| info.stack_cap());
        let Carried::Ammo {
            ammo: name,
            count: Some(count),
        } = &*items[target]
        else {
            continue;
        };
        if cap <= 0 || *count <= 0 || *count >= cap {
            continue;
        }
        let name = name.clone();
        let mut filled = *count;
        for source in items.iter_mut().skip(target + 1) {
            if filled >= cap {
                break;
            }
            if let Carried::Ammo {
                ammo,
                count: Some(rounds),
            } = &mut **source
            {
                if *ammo == name && *rounds > 0 {
                    let moved = (cap - filled).min(*rounds);
                    *rounds -= moved;
                    filled += moved;
                    changed = true;
                }
            }
        }
        if let Carried::Ammo { count, .. } = &mut *items[target] {
            *count = Some(filled);
        }
    }
    changed
}

/// Порядок предметов, при котором раскладка группы `def` (проходы по типам, затем первое свободное место) вмещает их все, и как можно плотнее. `None` — так не уложить (или у группы не обычная сетка, или у предмета нет размера). Индексы — в `items`.
#[must_use]
pub fn pack_order(def: &SlotDef, items: &[Carried], tables: &ItemTables) -> Option<Vec<usize>> {
    let grid = def.grid();
    if grid.capacity_mode() != Capacity::Normal {
        return None;
    }
    let mut feet = Vec::with_capacity(items.len());
    for item in items {
        feet.push(slots::footprint(item, tables)?);
    }
    // Проходы раскладки по типам неизменны: переставлять можно только внутри прохода.
    let mut buckets: [Vec<usize>; 4] = Default::default();
    for (index, item) in items.iter().enumerate() {
        buckets[usize::from(kind_bucket(slots::kind_of(item).bits()))].push(index);
    }
    let keys: [SortKey; 4] = [
        |(w, h)| (-h, -w),
        |(w, h)| (-(w * h), -h),
        |(w, h)| (-w, -h),
        |_| (0, 0),
    ];
    let mut best: Option<(i32, Vec<usize>)> = None;
    for key in keys {
        let order: Vec<usize> = buckets
            .iter()
            .flat_map(|bucket| {
                let mut sorted = bucket.clone();
                sorted.sort_by_key(|&index| key(feet[index]));
                sorted
            })
            .collect();
        if let Some(filled) = lay_out(&grid, &order, &feet) {
            let score = largest_free_rect(&filled);
            if best.as_ref().is_none_or(|(top, _)| score > *top) {
                best = Some((score, order));
            }
        }
    }
    if let Some((_, order)) = best {
        return Some(order);
    }
    let mut budget = SEARCH_BUDGET;
    let mut order = Vec::with_capacity(items.len());
    let remaining: Vec<Vec<usize>> = buckets.to_vec();
    search(&grid, &feet, remaining, &mut order, &mut budget).then_some(order)
}

/// Вместит ли обычная раскладка группы `def` предметы `items`, предложенные в порядке `order` (как порядок слотов склада): проходы по типам, внутри прохода — порядок `order`, каждый в первое свободное место.
#[must_use]
pub fn lays_out_in_order(
    def: &SlotDef,
    items: &[Carried],
    order: &[usize],
    tables: &ItemTables,
) -> bool {
    let mut feet = Vec::with_capacity(items.len());
    for item in items {
        let Some(foot) = slots::footprint(item, tables) else {
            return false;
        };
        feet.push(foot);
    }
    let mut ordered = order.to_vec();
    ordered.sort_by_key(|&index| kind_bucket(slots::kind_of(&items[index]).bits()));
    lay_out(&def.grid(), &ordered, &feet).is_some()
}

/// Раскладка в заданном порядке; `None`, если хоть один не влез.
fn lay_out(grid: &Grid, order: &[usize], feet: &[(i32, i32)]) -> Option<Grid> {
    let mut grid = grid.clone();
    for &index in order {
        let (w, h) = feet[index];
        grid.place(w, h)?;
    }
    Some(grid)
}

/// Перебор порядков внутри проходов с отсечением по свободной площади.
fn search(
    grid: &Grid,
    feet: &[(i32, i32)],
    mut remaining: Vec<Vec<usize>>,
    order: &mut Vec<usize>,
    budget: &mut usize,
) -> bool {
    while remaining.first().is_some_and(Vec::is_empty) {
        remaining.remove(0);
    }
    let Some(bucket) = remaining.first().cloned() else {
        return true;
    };
    let need: i32 = remaining
        .iter()
        .flatten()
        .map(|&index| feet[index].0 * feet[index].1)
        .sum();
    if free_cells(grid) < need {
        return false;
    }
    let mut tried: Vec<(i32, i32)> = Vec::new();
    for (position, &index) in bucket.iter().enumerate() {
        if *budget == 0 {
            return false;
        }
        let foot = feet[index];
        if tried.contains(&foot) {
            continue;
        }
        tried.push(foot);
        *budget -= 1;
        let mut next = grid.clone();
        if next.place(foot.0, foot.1).is_none() {
            continue;
        }
        let mut rest = remaining.clone();
        rest[0].remove(position);
        order.push(index);
        if search(&next, feet, rest, order, budget) {
            return true;
        }
        order.pop();
    }
    false
}

fn free_cells(grid: &Grid) -> i32 {
    let mut free = 0;
    for y in 0..grid.height() {
        for x in 0..grid.width() {
            if grid.cell(x, y) == Some(slots::CELL_FREE) {
                free += 1;
            }
        }
    }
    free
}

/// Площадь самого большого свободного прямоугольника — чем больше, тем крупнее вещь влезет потом.
fn largest_free_rect(grid: &Grid) -> i32 {
    let width = grid.width().max(0) as usize;
    let mut heights = vec![0_i32; width];
    let mut best = 0;
    for y in 0..grid.height() {
        for (x, height) in heights.iter_mut().enumerate() {
            *height = if grid.cell(x as i32, y) == Some(slots::CELL_FREE) {
                *height + 1
            } else {
                0
            };
        }
        for x in 0..width {
            let mut low = heights[x];
            for (span, &height) in heights[x..].iter().enumerate() {
                low = low.min(height);
                if low == 0 {
                    break;
                }
                best = best.max(low * (span as i32 + 1));
            }
        }
    }
    best
}

/// Переложить группу `group` плотно: её предметы (и `extra`, если передан) склеиваются ([`merge_ammo`]) и переписываются в порядке [`pack_order`]. `Err(extra)` — не уложить; тогда группа не тронута, а `extra` возвращается вызывающему.
pub fn repack_group(
    inventory: &mut Inventory<Carried>,
    group: Group,
    def: &SlotDef,
    tables: &ItemTables,
    extra: Option<Carried>,
) -> Result<(), Option<Carried>> {
    let mut items: Vec<Carried> = inventory
        .iter_group(group)
        .map(|(_, item)| item.clone())
        .collect();
    items.extend(extra.clone());
    merge_ammo(&mut items, tables);
    let Some(order) = pack_order(def, &items, tables) else {
        return Err(extra);
    };
    if !fits_slots(inventory, group, items.len()) {
        return Err(extra);
    }
    inventory.drain_group(group);
    for index in order {
        let _ = inventory.insert(group, items[index].clone());
    }
    Ok(())
}

/// Уплотнить несколько групп, не перенося предметы между ними: обоймы склеиваются через все группы (раньше в списке — полнее), каждая группа укладывается в своей сетке. Запасной путь [`repack_with_pockets`]. `false` — какую-то группу не уложить; тогда не тронуто ничего.
pub fn repack_groups(
    inventory: &mut Inventory<Carried>,
    groups: &[(Group, &SlotDef)],
    tables: &ItemTables,
) -> bool {
    let mut tagged: Vec<(usize, Carried)> = Vec::new();
    for (position, (group, _)) in groups.iter().enumerate() {
        tagged.extend(
            inventory
                .iter_group(*group)
                .map(|(_, item)| (position, item.clone())),
        );
    }
    top_up_stacks(tagged.iter_mut().map(|(_, item)| item).collect(), tables);
    tagged.retain(|(_, item)| !is_empty_stack(item));
    let mut plans: Vec<(Group, Vec<Carried>)> = Vec::new();
    for (position, (group, def)) in groups.iter().enumerate() {
        let own: Vec<Carried> = tagged
            .iter()
            .filter(|(owner, _)| *owner == position)
            .map(|(_, item)| item.clone())
            .collect();
        let Some(order) = pack_order(def, &own, tables) else {
            return false;
        };
        if !fits_slots(inventory, *group, own.len()) {
            return false;
        }
        plans.push((
            *group,
            order.into_iter().map(|index| own[index].clone()).collect(),
        ));
    }
    for (group, ordered) in plans {
        inventory.drain_group(group);
        for item in ordered {
            let _ = inventory.insert(group, item);
        }
    }
    true
}

/// Насколько предмет нужен в кармане: меньше — раньше. Аптечки и гранаты, затем патроны к стволу в руках (`caliber` — его калибр), затем прочие патроны, затем остальное; внутри — меньшие первыми.
fn pocket_priority(item: &Carried, tables: &ItemTables, caliber: Option<f32>) -> (u8, i32) {
    let rank = match item {
        Carried::Medikit { .. } => 0,
        Carried::Grenade(_) => 1,
        Carried::Ammo { .. } => {
            let fits_gun = caliber.is_some_and(|caliber| {
                item.ammo(tables)
                    .is_some_and(|info| info.caliber == caliber)
            });
            if fits_gun {
                2
            } else {
                3
            }
        }
        _ => 4,
    };
    let area = slots::footprint(item, tables).map_or(i32::MAX, |(w, h)| w * h);
    (rank, area)
}

/// Уплотнить карманы и рюкзак вместе: всё, что в них лежит, склеивается (обоймы) и раскладывается заново — сперва в карманы самое нужное под рукой ([`pocket_priority`]: аптечки, гранаты, патроны к стволу в руках), что влезает, остальное плотно в рюкзак. Руки, броня, голова и импланты не трогаются. Не уложить так — [`repack_groups`] (каждая группа на своём месте); `false` — не вышло и это, ничего не тронуто.
pub fn repack_with_pockets(
    inventory: &mut Inventory<Carried>,
    pockets: &[(Group, &SlotDef)],
    backpack: &SlotDef,
    tables: &ItemTables,
) -> bool {
    let caliber = inventory
        .iter_group(Group::Hands)
        .find_map(|(_, item)| item.weapon(tables))
        .map(|info| info.caliber);
    let mut pool: Vec<Carried> = pockets
        .iter()
        .flat_map(|(group, _)| inventory.iter_group(*group))
        .chain(inventory.iter_group(Group::Backpack))
        .map(|(_, item)| item.clone())
        .collect();
    merge_ammo(&mut pool, tables);
    pool.sort_by_key(|item| pocket_priority(item, tables, caliber));
    let mut taken = vec![false; pool.len()];
    let mut plans: Vec<(Group, Vec<Carried>)> = Vec::new();
    for (group, def) in pockets {
        let capacity = group.range(inventory.slot_count()).len();
        let mut chosen: Vec<Carried> = Vec::new();
        for (index, item) in pool.iter().enumerate() {
            if taken[index] || chosen.len() >= capacity {
                continue;
            }
            chosen.push(item.clone());
            if pack_order(def, &chosen, tables).is_some() {
                taken[index] = true;
            } else {
                chosen.pop();
            }
        }
        let order = pack_order(def, &chosen, tables).unwrap_or_default();
        plans.push((
            *group,
            order
                .into_iter()
                .map(|index| chosen[index].clone())
                .collect(),
        ));
    }
    let rest: Vec<Carried> = pool
        .iter()
        .zip(&taken)
        .filter(|(_, taken)| !**taken)
        .map(|(item, _)| item.clone())
        .collect();
    let Some(order) = pack_order(backpack, &rest, tables) else {
        let mut groups: Vec<(Group, &SlotDef)> = pockets.to_vec();
        groups.push((Group::Backpack, backpack));
        return repack_groups(inventory, &groups, tables);
    };
    plans.push((
        Group::Backpack,
        order.into_iter().map(|index| rest[index].clone()).collect(),
    ));
    for (group, ordered) in plans {
        inventory.drain_group(group);
        for item in ordered {
            let _ = inventory.insert(group, item);
        }
    }
    true
}

/// Хватит ли группе слотов склада на `count` предметов: рюкзак растёт, прочие группы фиксированы.
fn fits_slots(inventory: &Inventory<Carried>, group: Group, count: usize) -> bool {
    group == Group::Backpack || group.range(inventory.slot_count()).len() >= count
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::items::{AmmoInfo, ArmorInfo, DamageType, ItemCommon};
    use crate::logic::slots::SlotTable;

    /// Рюкзак и колено шипнутого `InventorySlots.txt`: рюкзак 29×10, левый верх 21×6 закрыт — узкая полоса высотой 4 снизу и широкая часть 8×10 справа.
    const SLOT_FIXTURE: &[u8] = b"\xed\xe0\xe7\xe2\xe0\xed\xe8\xe5 \xf1\xeb\xee\xf2\xe0\tx\ty\twidth\theight\tone_item\tleft_align\tunlimited\tselected_image\tsi_x\tsi_y\texpansion_mode\talways_busy\tregion0\tregion2\tregion3\r\n\
S_BACKPACK\t420\t309\t29\t10\t0\t0\t0\t\t420\t308\t\t1\t0,0,21,6\t\t\r\n\
S_KNEE_LEFT\t430\t265\t4\t4\t0\t1\t0\t\t430\t265\t0\t\t\t\t\r\n";

    fn defs() -> (SlotDef, SlotDef) {
        let table = SlotTable::parse("InventorySlots.txt", SLOT_FIXTURE).expect("таблица");
        (
            table.get("S_BACKPACK").expect("рюкзак").clone(),
            table.get("S_KNEE_LEFT").expect("колено").clone(),
        )
    }

    fn armor(tables: &mut ItemTables, name: &str, w: i32, h: i32) -> Carried {
        tables.armors.insert(
            name.to_owned(),
            ArmorInfo {
                common: ItemCommon {
                    item_width: w,
                    item_height: h,
                    ..ItemCommon::default()
                },
                ..ArmorInfo::default()
            },
        );
        Carried::Armor(name.to_owned())
    }

    fn ammo_table(tables: &mut ItemTables, name: &str, cap: i32) {
        tables.ammunition.insert(
            name.to_owned(),
            AmmoInfo {
                common: ItemCommon {
                    item_width: 2,
                    item_height: 2,
                    ..ItemCommon::default()
                },
                caliber: 9.0,
                shells_effect: String::new(),
                basic_damage: 0,
                additional_damage: 0,
                basic_damage_type: DamageType::None,
                additional_damage_type: DamageType::None,
                range: 0,
                falloff_level: 0,
                damage_falloff: 0,
                basic_quality: cap,
                damage_radius: 0.0,
                trace_effect: String::new(),
                hit_effect: String::new(),
            },
        );
    }

    fn pack(name: &str, count: i32) -> Carried {
        Carried::Ammo {
            ammo: name.to_owned(),
            count: Some(count),
        }
    }

    fn backpack_items(inventory: &Inventory<Carried>) -> Vec<Carried> {
        inventory
            .iter_group(Group::Backpack)
            .map(|(_, item)| item.clone())
            .collect()
    }

    #[test]
    fn stacks_of_one_round_merge_up_to_the_pack_capacity() {
        let mut tables = ItemTables::default();
        ammo_table(&mut tables, "a", 30);
        ammo_table(&mut tables, "b", 30);
        let mut items = vec![pack("a", 20), pack("b", 7), pack("a", 20), pack("a", 25)];
        assert!(merge_ammo(&mut items, &tables));
        assert_eq!(
            items,
            vec![pack("a", 30), pack("b", 7), pack("a", 30), pack("a", 5)]
        );
        let mut full = vec![pack("a", 30), pack("a", 30)];
        assert!(!merge_ammo(&mut full, &tables), "полные пачки не трогаются");
    }

    /// Пять пачек 5×4 и броня 8×6: в порядке «сначала пачки» раскладка съедает пачками широкую часть, и броне не остаётся места; укладка ставит броню первой, и влезает всё.
    #[test]
    fn a_tall_item_fits_once_the_small_ones_move_to_the_narrow_strip() {
        let (backpack, _) = defs();
        let mut tables = ItemTables::default();
        let mut items: Vec<Carried> = (0..5)
            .map(|index| armor(&mut tables, &format!("plate{index}"), 5, 4))
            .collect();
        items.push(armor(&mut tables, "vest", 8, 6));
        let as_given: Vec<usize> = (0..items.len()).collect();
        assert!(
            !lays_out_in_order(&backpack, &items, &as_given, &tables),
            "без перекладки броне места нет"
        );
        let order = pack_order(&backpack, &items, &tables).expect("уложить можно");
        assert!(lays_out_in_order(&backpack, &items, &order, &tables));
    }

    #[test]
    fn repacking_rewrites_the_slot_order_and_takes_the_new_item() {
        let (backpack, _) = defs();
        let mut tables = ItemTables::default();
        let mut inventory: Inventory<Carried> = Inventory::new();
        for index in 0..5 {
            let item = armor(&mut tables, &format!("plate{index}"), 5, 4);
            inventory
                .insert(Group::Backpack, item)
                .expect("рюкзак растёт");
        }
        let vest = armor(&mut tables, "vest", 8, 6);
        repack_group(
            &mut inventory,
            Group::Backpack,
            &backpack,
            &tables,
            Some(vest.clone()),
        )
        .expect("уложено");
        let items = backpack_items(&inventory);
        assert_eq!(items.len(), 6);
        assert!(items.contains(&vest));
        let order: Vec<usize> = (0..items.len()).collect();
        assert!(
            lays_out_in_order(&backpack, &items, &order, &tables),
            "обычная раскладка по новому порядку слотов вмещает всё"
        );
    }

    #[test]
    fn what_cannot_fit_at_all_is_refused_and_nothing_changes() {
        let (backpack, _) = defs();
        let mut tables = ItemTables::default();
        let mut inventory: Inventory<Carried> = Inventory::new();
        let first = armor(&mut tables, "vest_a", 8, 6);
        inventory.insert(Group::Backpack, first).expect("рюкзак");
        let before = backpack_items(&inventory);
        let second = armor(&mut tables, "vest_b", 8, 6);
        let refused = repack_group(
            &mut inventory,
            Group::Backpack,
            &backpack,
            &tables,
            Some(second.clone()),
        );
        assert_eq!(
            refused,
            Err(Some(second)),
            "второй высокой вещи нет места нигде"
        );
        assert_eq!(backpack_items(&inventory), before);
    }

    #[test]
    fn the_hotkey_merges_across_pockets_and_keeps_each_item_in_its_group() {
        let (backpack, knee) = defs();
        let mut tables = ItemTables::default();
        ammo_table(&mut tables, "a", 30);
        let plate = armor(&mut tables, "plate", 5, 4);
        let mut inventory: Inventory<Carried> = Inventory::new();
        inventory
            .insert(Group::KneeLeft, pack("a", 10))
            .expect("колено");
        inventory
            .insert(Group::Backpack, pack("a", 25))
            .expect("рюкзак");
        inventory
            .insert(Group::Backpack, plate.clone())
            .expect("рюкзак");
        assert!(repack_groups(
            &mut inventory,
            &[(Group::KneeLeft, &knee), (Group::Backpack, &backpack)],
            &tables,
        ));
        let knee_items: Vec<Carried> = inventory
            .iter_group(Group::KneeLeft)
            .map(|(_, item)| item.clone())
            .collect();
        assert_eq!(knee_items, vec![pack("a", 30)], "карман полнеет первым");
        let mut rest = backpack_items(&inventory);
        rest.sort_by_key(|item| format!("{item:?}"));
        assert_eq!(rest, vec![pack("a", 5), plate]);
    }

    /// Клавиша: гранаты и аптечки переезжают из рюкзака в карманы, крупное из карманов — в рюкзак; руки не трогаются.
    #[test]
    fn the_hotkey_moves_handy_items_into_the_pockets() {
        let (backpack, knee) = defs();
        let mut tables = ItemTables::default();
        tables.grenades.insert(
            "frag".to_owned(),
            crate::logic::items::GrenadeInfo {
                common: ItemCommon {
                    item_width: 2,
                    item_height: 2,
                    ..ItemCommon::default()
                },
                weight: 0.0,
                min_rank: 0,
                strength: 0,
                wisdom: 0,
                mp_to_activate: 0,
                range: 0,
                basic_damage: 0,
                additional_damage: 0,
                basic_damage_type: DamageType::None,
                additional_damage_type: DamageType::None,
                hold_model: String::new(),
                trace_effect: String::new(),
                hit_effect: String::new(),
            },
        );
        let grenade = Carried::Grenade("frag".to_owned());
        let plate = armor(&mut tables, "plate", 4, 4);
        let mut inventory: Inventory<Carried> = Inventory::new();
        inventory
            .insert(Group::KneeLeft, plate.clone())
            .expect("колено");
        for _ in 0..2 {
            inventory
                .insert(Group::Backpack, grenade.clone())
                .expect("рюкзак");
        }
        assert!(repack_with_pockets(
            &mut inventory,
            &[(Group::KneeLeft, &knee)],
            &backpack,
            &tables,
        ));
        let knee_items: Vec<Carried> = inventory
            .iter_group(Group::KneeLeft)
            .map(|(_, item)| item.clone())
            .collect();
        assert_eq!(
            knee_items,
            vec![grenade.clone(), grenade],
            "гранаты в кармане"
        );
        assert_eq!(backpack_items(&inventory), vec![plate], "броня в рюкзаке");
    }
}
