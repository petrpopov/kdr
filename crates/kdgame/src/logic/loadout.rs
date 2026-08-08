//! M7.0a: turning a spawned body's SEVEN NAME COLUMNS into a live, slotted inventory.
//!
//! The chain this module closes:
//!
//! ```text
//! PlacedCharacter::items          -- 7 (column, [name]) pairs straight off the spawn table
//!   -> Group::from_spawn_column   -- which pocket that column fills (death.rs)
//!   -> ItemSets::get(name).script -- the item_sets.txt script that name refers to
//!   -> inventory::instantiate     -- one ItemInstance per call, resolved against ItemTables
//!   -> Inventory::insert(group, ..) -- the live slot vector every combat consumer reads
//! ```
//!
//! Before this module a placed body carried only NAMES; nothing could be spent, dropped, fired or
//! stripped on death. `death::Inventory` (the slot container and its group arithmetic) and
//! `inventory::instantiate` (name -> typed record) both already existed and are NOT re-implemented
//! here -- this module is only the join between them.

use super::death::{Group, Inventory};
use super::inventory::{instantiate, ItemInstance, UnresolvedItem};
use super::item_sets::ItemSets;
use super::items::{ItemKind, ItemTables};
use super::spawn_runtime::PlacedCharacter;

/// The result of resolving every name in a body's seven columns against the item tables.
///
/// Most items land in `inventory`. Items that cannot be placed (unknown names, full groups) are
/// recorded in the three diagnostic vectors so a caller can log or surface them without aborting
/// the rest of the equip.
pub struct Loadout<'a> {
    pub inventory: Inventory<ItemInstance<'a>>,
    /// Items produced by `instantiate` whose script call named a record no table carries.
    pub unresolved: Vec<UnresolvedItem>,
    /// Column names that neither matched an item set nor resolved as a direct item-table lookup.
    pub unknown_names: Vec<String>,
    /// Items the original would have thrown `CasusImprovisus` for (group full). The port does not
    /// drop the game, but it does not hide the fact either -- hence a separate field.
    pub overflow: Vec<(Group, ItemInstance<'a>)>,
}

/// Resolve every name in a body's seven spawn columns into a live, slotted inventory.
///
/// The seven columns and the pockets they fill come from `sub_54C000` (see
/// [`super::spawn_runtime`]'s module doc) and `sub_516F50` (see [`super::death`]'s). What is NOT
/// claimed here: that the original resolves a column's name through `item_sets.txt` at spawn time
/// the way this does. That link is this port's own reading of the data -- every shipped cell in
/// those columns is an `item_sets.txt` key -- and no recon note covers the original's own
/// resolution path. Treat the WALK as recovered and the RESOLUTION as inferred.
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

/// A column cell that names an item table record DIRECTLY rather than an `item_sets.txt` key.
///
/// A real fallback, not a path the shipped data takes: every cell in the seven columns of every
/// shipped `Scripts/Spawn/*.txt` is an `item_sets.txt` key, and nothing in the format forbids
/// naming an item instead ([`super::hold::resolve_hands`] documents the same fallback for `hands`).
///
/// ⚠️ **Every `equipment.txt` record becomes [`ItemInstance::Implant`] here**, because
/// [`ItemKind`] has one `Equipment` variant while [`ItemInstance`] has five
/// (`Implant`/`Camera`/`Shield`/`Scanner`/`Medikit`) and only the script call that produced an
/// item knows which one was meant -- a bare name does not. A medikit named directly would arrive
/// as an implant. This costs nothing on the shipped corpus (no cell takes this path at all) and
/// is left rather than guessed from `equipment.txt`'s `type` column, which this port has not
/// checked against the original's own dispatch.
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

/// One insert, with a full group diverted to `overflow` instead of thrown away.
///
/// The `clone` is on the SUCCESS path too, which looks wasteful and is deliberate:
/// [`Inventory::insert`] consumes the item and its [`GroupFull`] error does not hand it back, so
/// the only way to keep a rejected item is to have kept a copy before the call. Cheap in practice
/// -- every [`ItemInstance`] variant is a table reference plus at most a `String`. Changing
/// `insert` to return the item on failure would be the real fix and belongs in [`super::death`],
/// whose slot arithmetic is byte-checked against the original; it is not worth reopening for this.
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
