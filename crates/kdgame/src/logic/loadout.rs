//! M7.0a: turning a spawned body's SEVEN NAME COLUMNS into a live, slotted inventory.
//!
//! Каркас. Тело реализации пишется по спецификации `/tmp/m7impl/spec-loadout.md`.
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
