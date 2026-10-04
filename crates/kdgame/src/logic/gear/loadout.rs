//! СЕМЬ КОЛОНОК ИМЁН порождённого тела → живой инвентарь по слотам.
//!
//! ```text
//! PlacedCharacter::items          -- 7 (column, [name]) pairs straight off the spawn table
//!   -> Group::from_spawn_column   -- which pocket that column fills (death.rs)
//!   -> ItemSets::get(name).script -- the item_sets.txt script that name refers to
//!   -> inventory::instantiate     -- one ItemInstance per call, resolved against ItemTables
//!   -> Inventory::insert(group, ..) -- the live slot vector every combat consumer reads
//! ```
//!
//! Раньше размещённое тело несло ИМЕНА: нечего было потратить, уронить, выстрелить, снять при
//! смерти. `death::Inventory` и `inventory::instantiate` существуют и не переписываются: модуль —
//! соединение.

use crate::logic::death::{Group, Inventory};
use crate::logic::inventory::{instantiate, ItemInstance, UnresolvedItem};
use crate::logic::item_sets::ItemSets;
use crate::logic::items::{ItemKind, ItemTables};
use crate::logic::spawn_runtime::PlacedCharacter;

/// Результат разрешения каждого имени из семи колонок тела против таблиц предметов.
///
/// Большинство предметов попадает в `inventory`. Предметы, которые нельзя разместить (неизвестные имена, полные группы), записываются в три диагностических вектора, чтобы вызывающий мог залогировать или показать их, не обрывая остальную экипировку.
pub struct Loadout<'a> {
    pub inventory: Inventory<ItemInstance<'a>>,
    /// Предметы, выданные `instantiate`, чей вызов скрипта назвал запись, которой нет ни в одной таблице.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub unresolved: Vec<UnresolvedItem>,
    /// Имена колонок, не совпавшие ни с набором предметов, ни с прямым поиском в таблице предметов.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub unknown_names: Vec<String>,
    /// Предметы, на которые оригинал бросил бы `CasusImprovisus` (группа полна). Порт игру не роняет, но и факт не прячет: поэтому отдельное поле.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub overflow: Vec<(Group, ItemInstance<'a>)>,
}

/// Разрешить каждое имя из семи колонок спавна тела в живой инвентарь по слотам.
///
/// Семь колонок и карманы, которые они заполняют, идут от `sub_54C000` (док [`crate::logic::spawn_runtime`]) и `sub_516F50` (док [`crate::logic::death`]). НЕ утверждается, что оригинал при спавне разрешает имя колонки через `item_sets.txt` так же: эта связь — собственное чтение порта (каждая поставляемая ячейка этих колонок — ключ `item_sets.txt`),
/// и разведка путь разрешения оригинала не покрывает. Считать ОБХОД восстановленным, а РАЗРЕШЕНИЕ выведенным.
#[must_use]
pub fn equip<'a>(sets: &ItemSets, tables: &'a ItemTables, body: &PlacedCharacter) -> Loadout<'a> {
    let mut inventory = Inventory::new();
    let mut unresolved: Vec<UnresolvedItem> = Vec::new();
    let mut unknown_names: Vec<String> = Vec::new();
    let mut overflow: Vec<(Group, ItemInstance<'a>)> = Vec::new();

    for (column, names) in &body.items {
        let group = match Group::from_spawn_column(column) {
            Some(g) => g,
            None => continue,
        };

        for name in names {
            if let Some(set) = sets.get(name) {
                let result = instantiate(&set.script, tables);
                unresolved.extend(result.unresolved);
                for item in result.items {
                    insert_or_overflow(&mut inventory, &mut overflow, group, item);
                }
            } else if let Some(kind) = tables.kind_of(name) {
                if let Some(item) = build_direct(tables, name, kind) {
                    insert_or_overflow(&mut inventory, &mut overflow, group, item);
                } else {
                    unknown_names.push(name.clone());
                }
            } else {
                unknown_names.push(name.clone());
            }
        }
    }

    Loadout {
        inventory,
        unresolved,
        unknown_names,
        overflow,
    }
}

/// Ячейка колонки, называющая запись таблицы предметов НАПРЯМУЮ, а не ключ `item_sets.txt`.
///
/// Запасной вариант (в поставляемых `Scripts/Spawn/*.txt` каждая ячейка — ключ `item_sets.txt`; то
/// же для `hands` — [`crate::logic::hold::resolve_hands`]). ⚠️ **Каждая запись `equipment.txt` становится
/// [`ItemInstance::Implant`]**: у [`ItemKind`] один `Equipment`, у [`ItemInstance`] пять, какой
/// имелся в виду, знает только вызов скрипта; аптечка по прямому имени пришла бы имплантом. На
/// корпусе не стоит ничего (путь не используется); по `type` `equipment.txt` не угадано (не сверено
/// с диспетчем оригинала).
fn build_direct<'a>(
    tables: &'a ItemTables,
    name: &str,
    kind: ItemKind,
) -> Option<ItemInstance<'a>> {
    match kind {
        ItemKind::Weapon => tables.weapons.get(name).map(|weapon| ItemInstance::Weapon {
            weapon,
            ammo: None,
            rounds: None,
        }),
        ItemKind::Ammo => tables
            .ammunition
            .get(name)
            .map(|ammo| ItemInstance::Ammo { ammo, count: None }),
        ItemKind::Armor => tables.armors.get(name).map(ItemInstance::Armor),
        ItemKind::Grenade => tables.grenades.get(name).map(ItemInstance::Grenade),
        ItemKind::Equipment => tables.equipment.get(name).map(ItemInstance::Implant),
    }
}

/// Одна вставка, где полная группа уходит в `overflow`, а не выбрасывается.
///
/// `clone` стоит и на ПУТИ УСПЕХА, что выглядит расточительно и сделано намеренно: [`Inventory::insert`] потребляет предмет, а его ошибка [`GroupFull`](crate::logic::combat::death::GroupFull) не возвращает его, так что сохранить отвергнутый предмет можно, только оставив копию до вызова. Дёшево: каждый вариант [`ItemInstance`] — ссылка на таблицу плюс не более `String`.
/// Настоящее исправление — чтобы `insert` возвращал предмет при отказе, и место ему в [`crate::logic::death`], чья арифметика слотов сверена по байтам с оригиналом; ради этого её не стоит открывать.
fn insert_or_overflow<'a>(
    inventory: &mut Inventory<ItemInstance<'a>>,
    overflow: &mut Vec<(Group, ItemInstance<'a>)>,
    group: Group,
    item: ItemInstance<'a>,
) {
    if inventory.insert(group, item.clone()).is_err() {
        overflow.push((group, item));
    }
}
