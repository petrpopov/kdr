//! What a body is holding, and what that does to it: the `hands` slot -> item record ->
//! animation class + held-prop `.SKIN`.
//!
//! The original's chain, each hop proved on the binary (`recon/annotations/kdgame.jsonl`,
//! `0x5401D0` and `0x547A50`):
//!
//! ```text
//! spawn table `weapons` column  -- an item_sets.txt SET name, not an item name
//!   -> ItemSets::get -> ThingScript -> inventory::instantiate -> the held record
//!     -> sub_537BB0  hold_type  (WeaponInfo+45)   -> sub_547A50 -> mask -> bit -> species column
//!     -> sub_537BA0  hold_model (WeaponInfo+0xDC) -> sub_449850 -> "animations/skins/items/…skin"
//! ```
//!
//! The last two halves come off the SAME `sub_548020` call, which is why they live in one module
//! here. The first hop is measured, not assumed: of the 434 (out of 735) placed `People` bodies
//! that carry anything, **0** name an item `sys_name` in their `hands` cell and all 434 name an
//! `item_sets.txt` record (`mag31_normal` -> `weapon (mag31, standart_police_shell, 14)`) — see
//! [`hands_item_name`] and `examples/dump_hold.rs`.
//!
//! # Which column, and the trap next to it
//!
//! The prop skin is `hold_model`, **not** `item_model`. On the shipped corpus the two are
//! indistinguishable — KDR's `hold_model` is `basename(item_model)` on all 49 `weapons.txt` rows
//! and both resolve to a shipped file 49/49 — so no amount of data-staring separates them; only
//! `sub_5401D0`'s field layout does. `item_model` sits next to `item_shader`/`item_width`/
//! `item_height`: it is the inventory icon and its grid footprint. See
//! [`crate::model::skin_mesh::weapon_skin_logical_path`].
//!
//! The animation class is `hold_type`, and it is the **bit number of a mask**, not the value of
//! the string's enum — see [`WeaponClass::from_hold_type`] for the three-hop derivation and the
//! full table.
//!
//! # Non-weapons in hands (`sub_548020`)
//!
//! `weapons.txt` only ever spells five of the eight classes (measured: `rifle` 20, `pistol` 12,
//! `autocannon` 8, `cannon` 6, `rocket` 3). The other three arrive from the item's *kind*:
//! `sub_548020` branches on the item view flags (`4`/`256`/`512` via `sub_537B80`/`sub_537B90`)
//! straight to mask `0x40` = `Grenade`, and on view `1024` (`sub_5165C0`) — as well as on empty
//! hands — to mask `0x01` = `Freehands`.
//!
//! **Divergence (deliberate, measured).** This port has not modelled the item view flags at all,
//! so it branches on the TABLE the record came from ([`ItemKind`]) instead:
//! [`ItemKind::Grenade`] takes the `Grenade` branch directly, and every other table reads its own
//! `hold_type` column. On the shipped data the two rules agree everywhere they can be compared:
//! all 9 `grenades.txt` rows spell `hold_type = grenade` anyway (so the kind branch and the
//! column branch pick the same column), and `equipment.txt` spells `freehands` on 8 rows,
//! `none` on 14 and `-` on 28. `armors.txt`/`ammunition.txt` have no `hold_type` column and no
//! `hold_model` column at all — nothing is ever held from them, and this module says so by
//! returning "class unchanged" rather than inventing one. Recorded in
//! `oracle/KNOWN_DIVERGENCES.md`.

use super::inventory::{instantiate, ItemInstance};
use super::item_sets::ItemSets;
use super::items::{ItemKind, ItemTables};
use super::spawn_runtime::PlacedCharacter;
use crate::model::skin_mesh::{item_skin_logical_path, weapon_skin_logical_path};
use crate::model::species::WeaponClass;

/// The [`PlacedCharacter::items`] slot a held item comes from. `super::spawn_runtime`'s own
/// module doc maps it: the original's `weapons` equipment column is this crate's `hands`.
pub const HANDS_SLOT: &str = "hands";

/// The class a body with nothing in its hands stands in: `sub_548020` gives empty hands mask
/// `0x01`, whose bit 0 is [`WeaponClass::Freehands`] — the first column of every `species/*.txt`
/// stance block.
pub const EMPTY_HANDS_CLASS: WeaponClass = WeaponClass::Freehands;

/// One resolved held item: everything the animation layer and the renderer need from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldItem {
    /// The `sys_name` the spawn table's `hands` cell named.
    pub sys_name: String,
    /// Which table it resolved in — the `sub_548020` branch selector, see the module doc.
    pub kind: ItemKind,
    /// The `hold_model` cell verbatim. May carry a subdirectory (`grenades.txt` writes
    /// `shells_new/grenade`), and may be empty where the table writes `-`.
    pub hold_model: String,
    /// The species-matrix column this item puts its holder in. `None` = **class unchanged**
    /// (`hold_type` is `none`/blank/unknown, so `sub_547A50`'s `switch` never fires) — see
    /// [`WeaponClass::from_hold_type`].
    pub class: Option<WeaponClass>,
    /// Logical archive path of the prop `.SKIN` (`sub_449850`), or `None` when `hold_model` is
    /// blank so there is no path to build. `weapons.txt` records go under
    /// `animations/skins/items/weapons/`, everything else one directory up — the module doc's
    /// `sub_449850` prefixes.
    pub skin_logical: Option<String>,
}

/// The name in a placed body's `hands` slot, if any.
///
/// **This is an `item_sets.txt` set name, not an item `sys_name`.** Measured across all 31
/// shipped levels: 434 of 735 placed `People` bodies carry something, and **0** of those names
/// is in any of the five item tables — every one of them (`mag31_normal`, `eagle6_normal`,
/// `beyker_gun`, …) is an `item_sets.txt` record whose script reads e.g.
/// `weapon (mag31, standart_police_shell, 14)`. [`resolve_hands`] takes that hop; [`resolve`]
/// only handles a bare item name.
///
/// A slot cell can name several sets (`ItemCell::All`/`Choice` resolve to a list); the hand
/// holds ONE, and `sub_548020` is a single-item call, so this takes the first. No shipped `hands`
/// cell resolves to more than one (measured, `examples/dump_hold.rs`).
#[must_use]
pub fn hands_item_name(body: &PlacedCharacter) -> Option<&str> {
    body.items
        .iter()
        .find(|(slot, _)| *slot == HANDS_SLOT)
        .and_then(|(_, items)| items.first())
        .map(String::as_str)
}

/// Resolves one `sys_name` into a [`HeldItem`], guessing which table owns it
/// ([`ItemTables::kind_of`]).
///
/// Prefer [`resolve_as`] when the caller already knows the table: `fiery_grenade` is in BOTH
/// `ammunition.txt` and `grenades.txt` (it is thrown as a grenade and fired as a round), and
/// `kind_of` reports it as `Ammo` — which carries no `hold_model` and no `hold_type`, so it would
/// resolve to "holds nothing, changes no class". [`resolve_hands`] always knows the table,
/// because the `item_sets.txt` call that produced the item named it.
///
/// `None` only when no table carries the name — the two shipped authoring slips
/// (`henric_specialist`, `hustav44`, see [`super::inventory`]) take this path, as does any spawn
/// cell naming an item that was never authored.
#[must_use]
pub fn resolve(tables: &ItemTables, sys_name: &str) -> Option<HeldItem> {
    resolve_as(tables, sys_name, tables.kind_of(sys_name)?)
}

/// [`resolve`] with the owning table given rather than guessed — see that function's doc for the
/// one shipped name where the guess is wrong.
///
/// `None` when `kind`'s table does not carry `sys_name`.
#[must_use]
pub fn resolve_as(tables: &ItemTables, sys_name: &str, kind: ItemKind) -> Option<HeldItem> {
    // Module doc: this port branches on the TABLE where `sub_548020` branches on the item's view
    // flags. `Grenade` short-circuits to its class; everything else reads its `hold_type` column.
    let (hold_model, class) = match kind {
        ItemKind::Weapon => {
            let weapon = tables.weapons.get(sys_name)?;
            (
                weapon.hold_model.clone(),
                WeaponClass::from_hold_type(&weapon.hold_type),
            )
        }
        ItemKind::Grenade => {
            let grenade = tables.grenades.get(sys_name)?;
            (grenade.hold_model.clone(), Some(WeaponClass::Grenade))
        }
        ItemKind::Equipment => {
            let equipment = tables.equipment.get(sys_name)?;
            (
                equipment.hold_model.clone(),
                WeaponClass::from_hold_type(&equipment.hold_type),
            )
        }
        // Neither table has a `hold_model` or a `hold_type` column: nothing is held from them,
        // and a body carrying one keeps whatever class it already had.
        ItemKind::Armor | ItemKind::Ammo => (String::new(), None),
    };
    let skin_logical = (!hold_model.is_empty()).then(|| match kind {
        ItemKind::Weapon => weapon_skin_logical_path(&hold_model),
        _ => item_skin_logical_path(&hold_model),
    });
    Some(HeldItem {
        sys_name: sys_name.to_owned(),
        kind,
        hold_model,
        class,
        skin_logical,
    })
}

/// [`resolve`] for a caller that has a bare name AND wants it to end up IN A HAND: the three
/// tables that can be held are tried in turn (`weapons.txt`, `grenades.txt`, `equipment.txt`)
/// instead of asking [`ItemTables::kind_of`] which table owns the name.
///
/// This exists because `kind_of`'s table order answers `Ammo` for `fiery_grenade` (see
/// [`resolve`]'s own doc), and `ammunition.txt` has neither a `hold_model` nor a `hold_type`
/// column — so the one name in the shipped corpus that a player would most want in a hand
/// resolves to "holds nothing, changes no class". `armors.txt` is skipped for the same reason:
/// armour is worn, not held.
///
/// ⚠️ **Порт-онли отладочный шов.** Единственный вызывающий — флаг `-give`
/// (`crate::level::scene::load_population`), у которого оригинала нет. Движок этой развилки не
/// проходит НИКОГДА: он приходит к предмету через вызов скрипта, который сам называет таблицу
/// ([`resolve_hands`]), и потому ничего не угадывает. Порядок трёх таблиц здесь — выбор порта,
/// а не воспроизведение чего-либо; на поставленных данных он значим ровно для одного имени
/// (`fiery_grenade`), остальные namespace'ы не пересекаются.
#[must_use]
pub fn resolve_holdable(tables: &ItemTables, sys_name: &str) -> Option<HeldItem> {
    [ItemKind::Weapon, ItemKind::Grenade, ItemKind::Equipment]
        .into_iter()
        .find_map(|kind| resolve_as(tables, sys_name, kind))
}

/// Resolves whatever a spawn table's `hands` cell named — an `item_sets.txt` set name first
/// ([`hands_item_name`]'s own doc: that is what every shipped cell actually holds), a bare item
/// `sys_name` as a fallback.
///
/// The set's script is instantiated exactly the way a container's contents are
/// ([`super::inventory::instantiate`], the same `ThingScript` interpreter), and the first
/// instance that can be HELD becomes the held item. `ammo(...)`/`money(...)`/`key(...)` entries
/// in the same set are skipped rather than taken: `weapon (mag31, standart_police_shell, 14)`
/// produces one `Weapon` instance with its rounds folded in, but sets that spell the rounds as a
/// separate call exist too and the hand still holds the weapon.
///
/// `None` when the name is neither a set nor an item, or when the set holds nothing holdable.
#[must_use]
pub fn resolve_hands(sets: &ItemSets, tables: &ItemTables, name: &str) -> Option<HeldItem> {
    if let Some(set) = sets.get(name) {
        let instantiated = instantiate(&set.script, tables);
        return instantiated
            .items
            .iter()
            .find_map(holdable_item)
            // The CALL already said which table the item came from, so this never has to guess
            // (`resolve`'s doc: guessing gets `fiery_grenade` wrong).
            .and_then(|(sys_name, kind)| resolve_as(tables, sys_name, kind));
    }
    // Not a set: the `hands` column's namespace is `item_sets.txt` on every shipped row, but
    // nothing in the format forbids naming an item directly, so this stays a real fallback.
    resolve(tables, name)
}

/// The `sys_name` AND owning table of an instantiated item that can occupy a hand, or `None` for
/// the entries that cannot (`ammo`, `money`, `key`, `info`, and worn `armor`).
///
/// The kind comes from the [`ItemInstance`] variant — i.e. from the `item_sets.txt` call that
/// produced it — never from a name lookup, so a name that lives in two tables resolves in the one
/// the script meant (see [`resolve`]).
fn holdable_item<'a>(instance: &'a ItemInstance<'a>) -> Option<(&'a str, ItemKind)> {
    match instance {
        ItemInstance::Weapon { weapon, .. } => Some((&weapon.common.sys_name, ItemKind::Weapon)),
        ItemInstance::Grenade(grenade) => Some((&grenade.common.sys_name, ItemKind::Grenade)),
        ItemInstance::Implant(equipment)
        | ItemInstance::Camera(equipment)
        | ItemInstance::Shield(equipment)
        | ItemInstance::Scanner(equipment)
        | ItemInstance::Medikit { equipment, .. } => {
            Some((&equipment.common.sys_name, ItemKind::Equipment))
        }
        ItemInstance::Key(_)
        | ItemInstance::Money(_)
        | ItemInstance::Ammo { .. }
        | ItemInstance::Armor(_)
        | ItemInstance::Info { .. } => None,
    }
}

/// The item a placed body is holding, already resolved. `None` for empty hands, or for a `hands`
/// cell naming something neither `item_sets.txt` nor the item tables carry.
#[must_use]
pub fn held_item(sets: &ItemSets, tables: &ItemTables, body: &PlacedCharacter) -> Option<HeldItem> {
    resolve_hands(sets, tables, hands_item_name(body)?)
}

/// Which `species/*.txt` column a placed body's animations come from.
///
/// [`EMPTY_HANDS_CLASS`] whenever the hands are empty, the named set/item does not resolve, or
/// the held item's `hold_type` is `none`/blank/unknown: `None` from
/// [`WeaponClass::from_hold_type`] means "the class does not change", and a body being created
/// has no earlier class to keep, so it starts where `sub_548020` starts an empty-handed one.
#[must_use]
pub fn weapon_class_of(
    sets: &ItemSets,
    tables: &ItemTables,
    body: &PlacedCharacter,
) -> WeaponClass {
    held_item(sets, tables, body)
        .and_then(|item| item.class)
        .unwrap_or(EMPTY_HANDS_CLASS)
}
