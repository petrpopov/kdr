//! M7.8: what a body actually CARRIES at runtime -- an owning mirror of
//! [`super::inventory::ItemInstance`].
//!
//! [`super::loadout::equip`] resolves a spawn row's seven name columns into
//! `Inventory<ItemInstance<'a>>`, and every variant of that type BORROWS its record out of
//! [`super::items::ItemTables`]. That is right for a one-shot resolve and wrong for a live game:
//! the scene has to own the tables AND the bodies, and a body holding a borrow into a sibling
//! field of the same struct cannot be expressed in Rust at all.
//!
//! So a carried item keeps the item's `sys_name` instead of a reference, and the holder looks the
//! record back up when it needs one. The names are the tables' own keys, so the lookup is exact
//! and cannot drift.
//!
//! This costs one map lookup per use and buys the ability to keep an inventory alive for the whole
//! level -- which is what every combat consumer needs.
