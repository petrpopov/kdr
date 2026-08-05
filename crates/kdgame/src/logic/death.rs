//! M6.5 tail: what a body's belongings do when the body dies -- `HumanDeathStrategy`'s slot 3
//! (`sub_582180`), and the slot bookkeeping it drives.
//!
//! [`super::health::Health::is_dead`] answers WHETHER a body is dead. This module answers what
//! happens to what it was carrying, and it is the same three-function machine the original uses
//! everywhere else it touches an inventory: `sub_520630` (open an iterator over a slot group),
//! `sub_516F50` (put an item into a group), `sub_51F670` (unlink one slot).
//!
//! # An inventory is one flat slot vector cut into groups
//!
//! There are no named pockets in the original. A body's storage is a single `vector<Thing*>`, and
//! every "pocket" is a half-open RANGE of indices into it. The boundaries are one static table at
//! VA `0x690014`, read here out of the raw PE rather than out of Hex-Rays:
//!
//! ```text
//! 0, 1, 2, 3, 4, 8, 12, 22, -1
//! ```
//!
//! `sub_520630(storage, iter, g, mask)` turns a group id `g` into `[table[g], table[g + 1])`, with
//! two special cases visible in its own code: `g == 7` ends at the vector's CURRENT length instead
//! of at `table[8]`, and `g == 8` is not a group at all -- it starts at slot 1 and runs to the
//! length, i.e. "everything". That is [`Group::range`].
//!
//! # Which group is which pocket -- proved, and it corrects an earlier note
//!
//! The spawn factory `sub_54C000` builds a seven-entry `(group, column)` pair array on the stack and
//! walks it. The immediates are real `mov dword ptr [ebp-N], imm` stores at `0x54C916..0x54C978`
//! (disassembled, not inferred):
//!
//! ```text
//! (1, 11) (2, 9) (3, 7) (4, 12) (5, 13) (7, 8) (6, 10)
//! ```
//!
//! The second number of each pair indexes the spawn table's column-descriptor array at VA
//! `0x704B88` -- 12-byte records of `{const char *name; int cached_index; int ordinal}`, the cache
//! sitting at `+4` (which is what the code actually pushes). Read out of the PE, the ordinals name
//! the columns:
//!
//! ```text
//! 0 (people)  1 phase  2 zone  3 direction  4 quantity  5 label  6 team
//! 7 hands  8 backpack  9 body  10 implants  11 head  12 knee_left  13 knee_right
//! ```
//!
//! Substituting gives [`GROUPS`], and every slot count it implies makes sense of the ranges above:
//!
//! | group | slots      | spawn column | why the width fits            |
//! |-------|------------|--------------|-------------------------------|
//! | 1     | `1`        | `head`       | one hat                       |
//! | 2     | `2`        | `body`       | one suit of armour            |
//! | 3     | `3`        | `hands`      | one weapon                    |
//! | 4     | `4..8`     | `knee_left`  | a four-slot leg pouch         |
//! | 5     | `8..12`    | `knee_right` | the other one                 |
//! | 6     | `12..22`   | `implants`   | ten implant sockets           |
//! | 7     | `22..`     | `backpack`   | unbounded -- the vector grows |
//!
//! This **replaces the equipment sentence of recon note `0x54C000`**, which read the same pair array
//! as `implants=1, grenades=2, weapons=3, knee_left=4, knee_right=5, armour=6, ammunition=7`. That
//! list is not in the binary: it takes each pair's SECOND number as a group id and supplies column
//! names from a vocabulary the spawn table does not use (`Scripts/Spawn/*.txt` has no `grenades`,
//! `weapons`, `armour` or `ammunition` column -- its header is `people phase zone quantity label
//! direction team hands implants backpack body head knee_left knee_right
//! dont.spawn.if.no_space`). `super::spawn_runtime`'s module doc inherited the error and its claim
//! that `backpack` and `head` have "no counterpart among the original's 7" is likewise wrong: both
//! have a group of their own, and `backpack` has the only unbounded one.
//!
//! Two independent checks agree with the corrected mapping. `sub_516F50` gives group 6 the only
//! install-time side effect in the whole table -- an item whose info kind is `8` is registered with
//! `sub_516CD0(storage[19], ...)`, which is what wearing an implant has to do -- and `sub_51F670`
//! gives groups 2 and 3 their own change notifications (`0x1E`, `0x1F`), plus a special case for
//! group 3 holding kind `1024`, i.e. the weapon in the hands.
//!
//! # Death itself (`sub_582180`)
//!
//! Two passes, and they are NOT both drops -- the earlier reading of this function called them
//! "two drop passes over masks 6 and 8", which conflated the group id with the type mask (the `2047`
//! both passes carry is the type mask, and `2047` accepts every type):
//!
//! 1. group **6**, the implants: each slot is unlinked and the item's own `vtable[0]` is called with
//!    `1`. `Thing`'s slot 0 is the scalar deleting destructor (`sub_536630`: it restores the base
//!    vtable, releases `this+4`, and `operator delete`s when the low bit of its argument is set), so
//!    these items are **destroyed**. Nothing of an implant survives its host.
//! 2. group **8**, everything from slot 1 on: each slot is unlinked and handed to `sub_53DD60`,
//!    which appends it to a world-level registry keyed by a position -- the physical **drop**.
//!
//! The order is load-bearing and [`strip_on_death`] keeps it: implants sit inside `[1, len)`, so
//! running the drop pass first would put them on the ground instead of destroying them.
//!
//! Slot **0** is touched by neither pass, and nothing can be in it: `sub_516F50` redirects an
//! insert aimed at group 0 (and at the pseudo-group 8) to group 7, so no code path ever writes it.
//! It is a reserved head of the vector, and [`Inventory::place`] is the only way this port can put
//! anything there at all.
//!
//! # The tail this module states but does not model
//!
//! After the two passes the original calls `sub_548450(x, 1)` -- which writes a byte at `+8` and
//! forwards `flag || (global & 2)` to the scene node's `vtable[76]` -- and then branches on bit
//! `0x200000` of the ENTITY: set means `sub_546430` (which unregisters the object and writes `-1`
//! over its scene id, i.e. it leaves the world), clear means `storage->vtable[6](3)` whose float
//! result is discarded. [`corpse_fate`] is that branch and nothing more. What selects the bit, and
//! what state `3` means, are both still UNRESOLVED; neither has a representation here to be wrong
//! about.
//!
//! Type masks are not modelled either. Every call in the death path passes `2047` (accept all), and
//! the table mapping an item to its type bit was never recovered, so [`Inventory`] iterates groups
//! whole rather than pretending to a filter it cannot evaluate.

use std::ops::Range;

/// Slot-group boundaries, VA `0x690014`, read from the raw PE. Group `g` covers
/// `[GROUP_STARTS[g], GROUP_STARTS[g + 1])` for `g < 7`; group 7 is open-ended (the original's own
/// `g == 7` branch ends it at the vector's length) and so has a start here but no end.
pub const GROUP_STARTS: [usize; 8] = [0, 1, 2, 3, 4, 8, 12, 22];

/// How many slots a fresh storage has before the backpack starts growing it: `GROUP_STARTS[7]`.
/// Everything below this index belongs to a fixed-width group.
pub const FIXED_SLOTS: usize = GROUP_STARTS[7];

/// The entity bit `sub_582180` branches on after emptying the inventory. Set means the body leaves
/// the world outright; see [`corpse_fate`].
pub const VANISH_BIT: u32 = 0x0020_0000;

/// One pocket of a body's storage -- a group id as the original's own functions take it.
///
/// [`Group::Everything`] is the pseudo-group `8`: not a range of the boundary table at all, but
/// "slot 1 to the end", which is how `sub_582180` sweeps a corpse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Group {
    /// Group 0 -- slot 0 alone. Nothing is ever inserted here (`sub_516F50` redirects group 0 to
    /// [`Group::Backpack`]) and neither death pass reads it.
    Reserved,
    Head,
    Body,
    /// The one slot the weapon in use occupies.
    Hands,
    KneeLeft,
    KneeRight,
    /// Ten sockets, destroyed with the body rather than dropped.
    Implants,
    /// The only unbounded group: when its range is full the storage vector grows.
    Backpack,
    /// The pseudo-group `8` -- slot 1 through the end, i.e. every group but [`Group::Reserved`].
    Everything,
}

/// Every real pocket paired with the `Scripts/Spawn/*.txt` column that fills it, in the order
/// `sub_54C000`'s stack array lists them (module doc). [`Group::Reserved`] and
/// [`Group::Everything`] are absent: neither names a column.
pub const GROUPS: [(Group, &str); 7] = [
    (Group::Head, "head"),
    (Group::Body, "body"),
    (Group::Hands, "hands"),
    (Group::KneeLeft, "knee_left"),
    (Group::KneeRight, "knee_right"),
    (Group::Backpack, "backpack"),
    (Group::Implants, "implants"),
];

impl Group {
    /// The number the original's own functions take and this module's docs quote.
    #[must_use]
    pub const fn code(self) -> usize {
        match self {
            Group::Reserved => 0,
            Group::Head => 1,
            Group::Body => 2,
            Group::Hands => 3,
            Group::KneeLeft => 4,
            Group::KneeRight => 5,
            Group::Implants => 6,
            Group::Backpack => 7,
            Group::Everything => 8,
        }
    }

    /// Inverse of [`Group::code`]; `None` for anything the original never passes.
    #[must_use]
    pub const fn from_code(code: usize) -> Option<Self> {
        match code {
            0 => Some(Group::Reserved),
            1 => Some(Group::Head),
            2 => Some(Group::Body),
            3 => Some(Group::Hands),
            4 => Some(Group::KneeLeft),
            5 => Some(Group::KneeRight),
            6 => Some(Group::Implants),
            7 => Some(Group::Backpack),
            8 => Some(Group::Everything),
            _ => None,
        }
    }

    /// The spawn-table column that fills this pocket, per [`GROUPS`].
    #[must_use]
    pub fn spawn_column(self) -> Option<&'static str> {
        GROUPS
            .iter()
            .find(|(group, _)| *group == self)
            .map(|(_, column)| *column)
    }

    /// Inverse of [`Group::spawn_column`]. The match is exact: the original resolves each column by
    /// name against the descriptor table, never by prefix or position.
    #[must_use]
    pub fn from_spawn_column(column: &str) -> Option<Self> {
        GROUPS
            .iter()
            .find(|(_, name)| *name == column)
            .map(|(group, _)| *group)
    }

    /// The slot range this group covers in a storage of `len` slots -- `sub_520630`'s own arithmetic,
    /// including both of its special cases (module doc).
    #[must_use]
    pub fn range(self, len: usize) -> Range<usize> {
        match self {
            Group::Everything => 1..len,
            Group::Backpack => GROUP_STARTS[7]..len,
            other => {
                let code = other.code();
                GROUP_STARTS[code]..GROUP_STARTS[code + 1]
            }
        }
    }

    /// Where an insert aimed at this group actually lands. `sub_516F50` starts by rewriting both
    /// group 0 and group 8 to group 7 -- neither is a real destination, so an item aimed at either
    /// goes into the backpack.
    #[must_use]
    const fn insert_target(self) -> Self {
        match self {
            Group::Reserved | Group::Everything => Group::Backpack,
            other => other,
        }
    }
}

/// A group with no free slot left. The original throws `CasusImprovisus` here (`sub_516F50`'s
/// `v3 != 7` branch); [`Group::Backpack`] can never produce one, because it grows instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroupFull {
    pub group: Group,
}

impl std::fmt::Display for GroupFull {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "slot group {} ({:?}) has no free slot",
            self.group.code(),
            self.group
        )
    }
}

/// A body's storage: the flat slot vector, cut into groups by [`GROUP_STARTS`].
///
/// Generic over the item, because nothing here reads one. The original's passes are pure slot
/// bookkeeping -- what an item IS only ever matters to the type mask, which this module does not
/// model (see the module doc).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inventory<T> {
    slots: Vec<Option<T>>,
}

impl<T> Default for Inventory<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Inventory<T> {
    /// An empty storage: [`FIXED_SLOTS`] empty slots, which is exactly enough for every bounded
    /// group. The backpack starts at the first index past them and grows from there.
    #[must_use]
    pub fn new() -> Self {
        Self {
            slots: (0..FIXED_SLOTS).map(|_| None).collect(),
        }
    }

    /// Current slot count -- the `(this[16] - this[15]) >> 2` both `sub_520630` and `sub_516F50`
    /// compute. Grows only when the backpack overflows its fixed range.
    #[must_use]
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    /// Never true: a storage always has [`FIXED_SLOTS`] slots. Present because clippy asks for it
    /// next to [`Inventory::len`], and because "no slots" and "no items" are different questions --
    /// [`Inventory::is_empty_of_items`] answers the second.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    /// Whether every slot is free.
    #[must_use]
    pub fn is_empty_of_items(&self) -> bool {
        self.slots.iter().all(Option::is_none)
    }

    #[must_use]
    pub fn slot(&self, slot: usize) -> Option<&T> {
        self.slots.get(slot).and_then(Option::as_ref)
    }

    /// Write one slot directly, returning whatever it held.
    ///
    /// The original has no such entry point -- every item it stores goes through
    /// [`Inventory::insert`], which is why slot 0 stays empty forever there. This exists for the
    /// port's own reconstruction paths (a save file, a test) and for reaching slot 0 at all; it does
    /// not grow the vector, and a slot index past the end is refused.
    pub fn place(&mut self, slot: usize, item: T) -> Option<T> {
        match self.slots.get_mut(slot) {
            Some(cell) => cell.replace(item),
            None => Some(item),
        }
    }

    /// `sub_516F50`: put `item` into the first free slot of `group`, returning that slot.
    ///
    /// Groups 0 and 8 are rewritten to the backpack first ([`Group::insert_target`]). A full
    /// backpack grows the vector by one and lands there; any other full group is the original's
    /// `CasusImprovisus`, reported here as [`GroupFull`].
    pub fn insert(&mut self, group: Group, item: T) -> Result<usize, GroupFull> {
        let target = group.insert_target();
        let range = target.range(self.len());
        if let Some(free) = range.clone().find(|slot| self.slots[*slot].is_none()) {
            self.slots[free] = Some(item);
            return Ok(free);
        }
        if target == Group::Backpack {
            self.slots.push(Some(item));
            return Ok(self.len() - 1);
        }
        Err(GroupFull { group: target })
    }

    /// `sub_51F670`: empty one slot and hand back what it held.
    pub fn take(&mut self, slot: usize) -> Option<T> {
        self.slots.get_mut(slot).and_then(Option::take)
    }

    /// Walk a group's occupied slots in index order -- `sub_520630` plus `sub_513B40`'s skip of
    /// empty slots, with the type mask left at the death path's own `2047` (accept all).
    pub fn iter_group(&self, group: Group) -> impl Iterator<Item = (usize, &T)> {
        group
            .range(self.len())
            .filter_map(|slot| self.slots[slot].as_ref().map(|item| (slot, item)))
    }

    /// Empty a group, in the same order [`Inventory::iter_group`] walks it.
    pub fn drain_group(&mut self, group: Group) -> Vec<T> {
        let slots: Vec<usize> = group
            .range(self.len())
            .filter(|slot| self.slots[*slot].is_some())
            .collect();
        slots
            .into_iter()
            .filter_map(|slot| self.slots[slot].take())
            .collect()
    }
}

/// What `sub_582180`'s two passes made of a body's belongings.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Spoils<T> {
    /// Pass one, group 6: the implants, deleted outright.
    pub destroyed: Vec<T>,
    /// Pass two, group 8: everything else, handed to the world.
    pub dropped: Vec<T>,
}

/// `sub_582180`'s inventory half: destroy the implants, then drop the rest.
///
/// Running the passes in this order is what makes them differ at all -- group 8 contains group 6,
/// so a drop-first sweep would put implants on the ground. See the module doc.
pub fn strip_on_death<T>(inventory: &mut Inventory<T>) -> Spoils<T> {
    let destroyed = inventory.drain_group(Group::Implants);
    let dropped = inventory.drain_group(Group::Everything);
    Spoils { destroyed, dropped }
}

/// What becomes of the body itself once its inventory is empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CorpseFate {
    /// `sub_546430`: unregistered from the scene, its id overwritten with `-1`. The body is gone.
    RemovedFromScene,
    /// `storage->vtable[6](3)`: the object stays and takes state `3`. What state `3` means is
    /// UNRESOLVED -- this variant names the branch, not its effect.
    CorpseState,
}

/// `sub_582180`'s closing branch on [`VANISH_BIT`] of the dying ENTITY (not of its storage).
#[must_use]
pub const fn corpse_fate(entity_flags: u32) -> CorpseFate {
    if entity_flags & VANISH_BIT != 0 {
        CorpseFate::RemovedFromScene
    } else {
        CorpseFate::CorpseState
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The boundary table as read from VA `0x690014`. Pinned as a literal so a mutation to
    /// [`GROUP_STARTS`] fails here rather than silently re-cutting every pocket.
    #[test]
    fn group_starts_match_the_table_in_the_binary() {
        assert_eq!(GROUP_STARTS, [0, 1, 2, 3, 4, 8, 12, 22]);
        assert_eq!(FIXED_SLOTS, 22);
    }

    /// Every bounded group's exact range, and the widths the module doc justifies: one slot each for
    /// head/body/hands, four per knee, ten implant sockets.
    #[test]
    fn each_bounded_group_covers_its_own_range() {
        let len = FIXED_SLOTS;
        assert_eq!(Group::Reserved.range(len), 0..1);
        assert_eq!(Group::Head.range(len), 1..2);
        assert_eq!(Group::Body.range(len), 2..3);
        assert_eq!(Group::Hands.range(len), 3..4);
        assert_eq!(Group::KneeLeft.range(len), 4..8);
        assert_eq!(Group::KneeRight.range(len), 8..12);
        assert_eq!(Group::Implants.range(len), 12..22);
        assert_eq!(Group::Implants.range(len).count(), 10);
    }

    /// The two ranges that end at the vector's LENGTH rather than at a table entry: the backpack and
    /// the "everything" pseudo-group. Measured on a grown vector so a mutation that ended either at
    /// `GROUP_STARTS[7]` would be caught.
    #[test]
    fn open_ended_groups_follow_the_vector_length() {
        let len = FIXED_SLOTS + 3;
        assert_eq!(Group::Backpack.range(len), 22..25);
        assert_eq!(Group::Everything.range(len), 1..25);
    }

    /// "Everything" starts at slot 1, not at slot 0 -- the reserved slot is outside every sweep.
    #[test]
    fn everything_skips_the_reserved_slot() {
        assert_eq!(Group::Everything.range(FIXED_SLOTS).start, 1);
        assert!(!Group::Everything
            .range(FIXED_SLOTS)
            .contains(&Group::Reserved.range(FIXED_SLOTS).start));
    }

    /// The group ids round-trip against the numbers the original's calls carry, and 9 is not a
    /// group.
    #[test]
    fn group_codes_round_trip_and_stop_at_eight() {
        for code in 0..=8 {
            let group = Group::from_code(code).expect("0..=8 are all groups");
            assert_eq!(group.code(), code);
        }
        assert_eq!(Group::from_code(9), None);
    }

    /// The corrected column mapping (module doc). Spelled out per pocket rather than looped over
    /// [`GROUPS`], so a mutation to the table fails against something independent of it.
    #[test]
    fn each_pocket_names_its_spawn_column() {
        assert_eq!(Group::Head.spawn_column(), Some("head"));
        assert_eq!(Group::Body.spawn_column(), Some("body"));
        assert_eq!(Group::Hands.spawn_column(), Some("hands"));
        assert_eq!(Group::KneeLeft.spawn_column(), Some("knee_left"));
        assert_eq!(Group::KneeRight.spawn_column(), Some("knee_right"));
        assert_eq!(Group::Backpack.spawn_column(), Some("backpack"));
        assert_eq!(Group::Implants.spawn_column(), Some("implants"));
        assert_eq!(Group::Reserved.spawn_column(), None);
        assert_eq!(Group::Everything.spawn_column(), None);
    }

    /// Column lookup is exact, and it is the inverse of [`Group::spawn_column`]. `knee` is a prefix
    /// of two real columns and must still resolve to neither.
    #[test]
    fn column_lookup_is_exact_and_inverse() {
        for (group, column) in GROUPS {
            assert_eq!(Group::from_spawn_column(column), Some(group));
        }
        assert_eq!(Group::from_spawn_column("knee"), None);
        assert_eq!(Group::from_spawn_column("implant"), None);
        assert_eq!(Group::from_spawn_column("team"), None);
    }

    /// A fresh storage is 22 empty slots.
    #[test]
    fn a_fresh_inventory_is_all_fixed_slots_and_no_items() {
        let inventory: Inventory<&str> = Inventory::new();
        assert_eq!(inventory.len(), FIXED_SLOTS);
        assert!(inventory.is_empty_of_items());
        assert!(!inventory.is_empty());
    }

    /// An insert lands on the first free slot of its own range, and a second insert into a
    /// four-wide group takes the next one rather than displacing the first.
    #[test]
    fn insert_fills_the_first_free_slot_of_the_group() {
        let mut inventory = Inventory::new();
        assert_eq!(inventory.insert(Group::Hands, "mag31"), Ok(3));
        assert_eq!(inventory.insert(Group::KneeLeft, "clip_a"), Ok(4));
        assert_eq!(inventory.insert(Group::KneeLeft, "clip_b"), Ok(5));
        assert_eq!(inventory.slot(3), Some(&"mag31"));
        assert_eq!(inventory.slot(4), Some(&"clip_a"));
        assert_eq!(inventory.slot(5), Some(&"clip_b"));
    }

    /// A one-slot group refuses its second item the way `sub_516F50` throws, naming the group it
    /// refused.
    #[test]
    fn a_full_bounded_group_is_refused() {
        let mut inventory = Inventory::new();
        assert_eq!(inventory.insert(Group::Body, "combat_suit"), Ok(2));
        assert_eq!(
            inventory.insert(Group::Body, "second_suit"),
            Err(GroupFull { group: Group::Body })
        );
        assert_eq!(inventory.slot(2), Some(&"combat_suit"));
    }

    /// The backpack never refuses: past slot 21 the vector grows, one slot per item.
    #[test]
    fn the_backpack_grows_instead_of_refusing() {
        let mut inventory = Inventory::new();
        assert_eq!(inventory.insert(Group::Backpack, "first"), Ok(22));
        assert_eq!(inventory.len(), FIXED_SLOTS + 1);
        assert_eq!(inventory.insert(Group::Backpack, "second"), Ok(23));
        assert_eq!(inventory.len(), FIXED_SLOTS + 2);
        assert_eq!(inventory.slot(23), Some(&"second"));
    }

    /// A freed backpack slot is refilled before the vector grows again -- the original scans its
    /// range for a hole first.
    #[test]
    fn a_freed_backpack_slot_is_reused_before_growing() {
        let mut inventory = Inventory::new();
        inventory.insert(Group::Backpack, "first").expect("empty");
        inventory.insert(Group::Backpack, "second").expect("grows");
        assert_eq!(inventory.take(22), Some("first"));
        assert_eq!(inventory.insert(Group::Backpack, "third"), Ok(22));
        assert_eq!(inventory.len(), FIXED_SLOTS + 2);
    }

    /// Both non-destinations redirect to the backpack (`sub_516F50`'s opening rewrite), so nothing
    /// can be inserted into slot 0.
    #[test]
    fn group_zero_and_group_eight_insert_into_the_backpack() {
        let mut inventory = Inventory::new();
        assert_eq!(inventory.insert(Group::Reserved, "a"), Ok(22));
        assert_eq!(inventory.insert(Group::Everything, "b"), Ok(23));
        assert_eq!(inventory.slot(0), None);
    }

    /// Iteration yields occupied slots in index order and skips the holes between them.
    #[test]
    fn iteration_walks_occupied_slots_in_order() {
        let mut inventory = Inventory::new();
        inventory.insert(Group::KneeLeft, "a").expect("free");
        inventory.insert(Group::KneeLeft, "b").expect("free");
        inventory.insert(Group::KneeLeft, "c").expect("free");
        inventory.take(5);
        let seen: Vec<(usize, &str)> = inventory
            .iter_group(Group::KneeLeft)
            .map(|(slot, item)| (slot, *item))
            .collect();
        assert_eq!(seen, vec![(4, "a"), (6, "c")]);
    }

    /// Builds a body carrying one of everything, in slot order.
    fn loaded_body() -> Inventory<&'static str> {
        let mut inventory = Inventory::new();
        inventory.insert(Group::Head, "helmet").expect("free");
        inventory.insert(Group::Body, "combat_suit").expect("free");
        inventory.insert(Group::Hands, "mag31").expect("free");
        inventory.insert(Group::KneeLeft, "clip").expect("free");
        inventory.insert(Group::KneeRight, "grenade").expect("free");
        inventory
            .insert(Group::Implants, "electric_implant")
            .expect("free");
        inventory.insert(Group::Backpack, "medikit").expect("free");
        inventory
    }

    /// The whole of `sub_582180`'s inventory half: implants destroyed, everything else dropped in
    /// slot order, storage left empty.
    #[test]
    fn death_destroys_the_implants_and_drops_the_rest_in_slot_order() {
        let mut inventory = loaded_body();
        let spoils = strip_on_death(&mut inventory);
        assert_eq!(spoils.destroyed, vec!["electric_implant"]);
        assert_eq!(
            spoils.dropped,
            vec![
                "helmet",
                "combat_suit",
                "mag31",
                "clip",
                "grenade",
                "medikit"
            ]
        );
        assert!(inventory.is_empty_of_items());
    }

    /// The pass ORDER, pinned on its own: an implant must never reach the ground. Swap the two
    /// passes and this fails while the test above still shows every item accounted for.
    #[test]
    fn an_implant_never_reaches_the_ground() {
        let mut inventory = loaded_body();
        let spoils = strip_on_death(&mut inventory);
        assert!(!spoils.dropped.contains(&"electric_implant"));
        assert_eq!(spoils.destroyed.len(), 1);
    }

    /// All ten implant sockets die together, and none of them is dropped.
    #[test]
    fn every_implant_socket_is_destroyed() {
        let mut inventory = Inventory::new();
        for _ in 0..10 {
            inventory.insert(Group::Implants, "implant").expect("free");
        }
        assert_eq!(
            inventory.insert(Group::Implants, "eleventh"),
            Err(GroupFull {
                group: Group::Implants
            })
        );
        let spoils = strip_on_death(&mut inventory);
        assert_eq!(spoils.destroyed.len(), 10);
        assert!(spoils.dropped.is_empty());
    }

    /// Neither pass reads slot 0. Nothing the original does can put an item there, so this uses
    /// [`Inventory::place`] to prove the sweep's lower bound rather than the insert rule.
    #[test]
    fn the_reserved_slot_survives_death() {
        let mut inventory = loaded_body();
        assert_eq!(inventory.place(0, "reserved"), None);
        let spoils = strip_on_death(&mut inventory);
        assert!(!spoils.dropped.contains(&"reserved"));
        assert!(!spoils.destroyed.contains(&"reserved"));
        assert_eq!(inventory.slot(0), Some(&"reserved"));
    }

    /// A body carrying nothing dies without producing anything.
    #[test]
    fn an_empty_body_yields_no_spoils() {
        let mut inventory: Inventory<&str> = Inventory::new();
        let spoils = strip_on_death(&mut inventory);
        assert!(spoils.destroyed.is_empty());
        assert!(spoils.dropped.is_empty());
    }

    /// Backpack contents past the fixed slots drop too -- the sweep runs to the vector's length, not
    /// to slot 21.
    #[test]
    fn grown_backpack_slots_are_dropped_as_well() {
        let mut inventory = Inventory::new();
        for name in ["a", "b", "c"] {
            inventory.insert(Group::Backpack, name).expect("grows");
        }
        assert_eq!(inventory.len(), FIXED_SLOTS + 3);
        let spoils = strip_on_death(&mut inventory);
        assert_eq!(spoils.dropped, vec!["a", "b", "c"]);
    }

    /// [`Inventory::place`] refuses an index past the end rather than growing the vector, handing
    /// the item straight back.
    #[test]
    fn place_refuses_a_slot_past_the_end() {
        let mut inventory: Inventory<&str> = Inventory::new();
        assert_eq!(inventory.place(FIXED_SLOTS, "nowhere"), Some("nowhere"));
        assert_eq!(inventory.len(), FIXED_SLOTS);
    }

    /// The closing branch on the entity's own bit.
    #[test]
    fn the_vanish_bit_decides_the_corpse() {
        assert_eq!(VANISH_BIT, 0x0020_0000);
        assert_eq!(corpse_fate(VANISH_BIT), CorpseFate::RemovedFromScene);
        assert_eq!(corpse_fate(0), CorpseFate::CorpseState);
        assert_eq!(corpse_fate(!VANISH_BIT), CorpseFate::CorpseState);
        assert_eq!(corpse_fate(VANISH_BIT | 0x1), CorpseFate::RemovedFromScene);
    }

    /// A full group reports itself in words a log can carry.
    #[test]
    fn a_full_group_says_which_one() {
        let full = GroupFull {
            group: Group::Hands,
        };
        assert_eq!(full.to_string(), "slot group 3 (Hands) has no free slot");
    }
}
