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
//! # Where a dropped item lands (`sub_546160`)
//!
//! Not on the hex centre. `sub_546900` turns the corpse's world position into hex coordinates,
//! `sub_546160` looks that hex up in the grid (`x + y * width`, 56 bytes a hex) and takes its centre
//! -- then SCATTERS it, drawing four reals in this order (disassembled at `0x5461A6..0x546232`, with
//! all three constants read from `.data` rather than from Hex-Rays):
//!
//! ```text
//! magX = draw() * 0.45      // 0x692630 = 0x3EE66666
//! magY = draw() * 0.45
//! x = centre.x + (draw() < 0.5 ? -magX : magX)   // 0x682AB4 = 0.5, comiss/jbe
//! y = centre.y + (draw() < 0.5 ? -magY : magY)   // negation is xorps with the sign mask 0x682330
//! z = centre.z                                    // untouched -- items land at hex height
//! ```
//!
//! So each item lands somewhere in a `0.9 x 0.9` square centred on the hex, and each one costs FOUR
//! draws off the real-valued generator ([`super::rng::Lehmer::next_f32`]) -- [`scatter_drop`]. Note
//! the magnitude and the sign are separate draws, so the distribution is symmetric but NOT uniform
//! over the square: it is the triangle-free product of two `|U| * 0.45` marginals.
//!
//! The registry itself (`sub_53DD60`, over the lazily-created global at `dword_70FD10`) is a vector
//! of `(item, handle)` pairs that REUSES the first freed entry before appending, and writes the
//! entry's index back into the item -- into the very field that held its slot index while it was in
//! a storage. [`WorldDrops`] is that vector.
//!
//! # The tail this module states but does not model
//!
//! After the two passes the original calls `sub_548450(x, 1)` -- which writes a byte at `+8` and
//! forwards `flag || (global & 2)` to the scene node's `vtable[76]` -- and then branches on bit
//! `0x200000` of the ENTITY: set means `sub_546430` (which unregisters the object and writes `-1`
//! over its scene id, i.e. it leaves the world), clear means `storage->vtable[6](3)` whose float
//! result is discarded. [`corpse_fate`] is that branch and nothing more.
//!
//! **What sets the bit is now known**, and it is the damage pipeline:
//! [`super::damage::tears_the_body_apart`]. `sub_584D60` sums the points one damage event actually
//! took off the body and sets `0x200000` when that total reaches `explosion_damage_base`, i.e. `70`
//! at the shipped constants. So the bit means "blown apart". See `damage`'s module doc for the
//! disassembly.
//!
//! **The bit takes away the BODY, not the loot** -- corrected 2026-08-08, and an earlier revision
//! of this very paragraph had it wrong ("leaves neither a corpse nor anything on the ground"). Both
//! inventory passes, `sub_53DD60` included, run BEFORE the branch in `sub_582180`'s disassembled
//! order, so the belongings are already on the ground by the time `sub_546430` unregisters the
//! object. `crate::level::scene::GameScene::retire_dead_body` follows the code, and
//! `a_torn_apart_body_still_drops_its_loot_and_only_its_fate_changes` is what holds it there.
//!
//! What state `3` RENDERS is still unread, but it is no longer a mystery number: the same
//! `vtable[6]` takes `4` and `7` for the light and heavy hit reactions
//! ([`super::damage::hit_reaction`]), so `3` is one of a family of state codes.
//!
//! Type masks are not modelled either. Every call in the death path passes `2047` (accept all), and
//! the table mapping an item to its type bit was never recovered, so [`Inventory`] iterates groups
//! whole rather than pretending to a filter it cannot evaluate.

use serde::{Deserialize, Serialize};

use super::rng::Lehmer;
use std::ops::Range;

/// Half-width of the square a dropped item scatters over, VA `0x692630` (`0x3EE66666`, which is
/// what `0.45` rounds to in single precision). See the module doc's drop section.
pub const DROP_SCATTER: f32 = 0.45;

/// The threshold `sub_546160` compares each sign draw against, VA `0x682AB4`. A draw strictly BELOW
/// it flips the offset negative (`comiss` + `jbe`, so the equal case does NOT flip).
pub const DROP_SIGN_THRESHOLD: f32 = 0.5;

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
/// ⭐ KDR-147 P9 волна 2: serde — склад тела едет в сейве целиком (проект
/// `2026-09-20-saves-design.md` §2.3); generic-вывод требует `T: Serialize`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
    ///
    /// Deliberately NOT called `len`: a storage always has at least [`FIXED_SLOTS`] slots, so the
    /// `is_empty` that clippy would then demand alongside it could only ever answer `false`. The
    /// question worth asking is [`Inventory::is_empty_of_items`].
    #[must_use]
    pub fn slot_count(&self) -> usize {
        self.slots.len()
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

    /// Mutable access to what one slot holds.
    ///
    /// The original never needs this, because a storage holds POINTERS: `AmmoDec` (`sub_5BA990`)
    /// reaches the magazine object straight through the entity and writes its count without asking
    /// the storage at all. This port's [`Inventory`] owns its items, so the same "change the item,
    /// leave it where it is" write has to go through the slot -- and it must stay distinct from
    /// [`Inventory::place`], which REPLACES an item and is how slot 0 gets written.
    pub fn slot_mut(&mut self, slot: usize) -> Option<&mut T> {
        self.slots.get_mut(slot).and_then(Option::as_mut)
    }

    /// Write one slot directly, returning whatever it held.
    ///
    /// The original has no such entry point -- every item it stores goes through
    /// [`Inventory::insert`], which is why slot 0 stays empty forever there. This exists for the
    /// port's own reconstruction paths (a save file, a test) and for reaching slot 0 at all; it does
    /// not grow the vector, and a slot index past the end is refused.
    /// Дорастить вектор слотов до `count`, добивая пустыми.
    ///
    /// Расти умеет только рюкзак: [`Inventory::insert`] дописывает слот, когда его фиксированный
    /// диапазон заполнен (`sub_516F50`). Поэтому копии инвентаря СЛОТ В СЛОТ (например
    /// [`super::carried::carry`]) обязаны сперва дорастить приёмник — иначе [`Inventory::place`]
    /// честно вернёт предмет обратно, а вызывающий, который возврат игнорирует, молча его потеряет.
    pub fn grow_to(&mut self, count: usize) {
        while self.slots.len() < count {
            self.slots.push(None);
        }
    }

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
        let range = target.range(self.slot_count());
        if let Some(free) = range.clone().find(|slot| self.slots[*slot].is_none()) {
            self.slots[free] = Some(item);
            return Ok(free);
        }
        if target == Group::Backpack {
            self.slots.push(Some(item));
            return Ok(self.slot_count() - 1);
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
            .range(self.slot_count())
            .filter_map(|slot| self.slots[slot].as_ref().map(|item| (slot, item)))
    }

    /// Walk EVERY occupied slot in index order, ignoring group boundaries -- `sub_520630` with
    /// `a3 == 8`, the arm that starts at slot `1` and runs to `(this[16] - this[15]) >> 2` instead
    /// of at a group's own bounds. That is the arm `sub_566F50` uses to hunt for a door key.
    ///
    /// Its type mask (`a4`) is NOT applied here: this port has no per-item category word, and its
    /// one caller wants the `key(...)` items, which it recognises by variant.
    pub fn iter_items(&self) -> impl Iterator<Item = (usize, &T)> {
        self.slots
            .iter()
            .enumerate()
            .filter_map(|(slot, item)| item.as_ref().map(|item| (slot, item)))
    }

    /// Walk every occupied slot OUTSIDE `group`, in index order.
    ///
    /// ⭐ **KDR-147 (баг 1, живой прогон 17.09).** What the bring tract's Finder/Taker scan reads.
    /// A thing in its socket is part of the body, not a carried thing: the group-6 sockets are
    /// "destroyed with the body rather than dropped" ([`strip_on_death`]), and the game has no
    /// verb to take an implant out. The port therefore narrows the scan to the loose slots --
    /// see [`crate::logic::bring`]'s module doc for the full divergence note (the original's
    /// `sub_628D50` does read rank 6 off a non-civilian holder's storage; the narrowing is the
    /// owner's decree that fixed the installed database implant being handed over to Toru).
    pub fn iter_items_outside(&self, group: Group) -> impl Iterator<Item = (usize, &T)> {
        let excluded = group.range(self.slot_count());
        self.slots
            .iter()
            .enumerate()
            .filter(move |(slot, item)| !excluded.contains(slot) && item.is_some())
            .map(|(slot, item)| (slot, item.as_ref().expect("filtered above")))
    }

    /// Empty a group, in the same order [`Inventory::iter_group`] walks it.
    pub fn drain_group(&mut self, group: Group) -> Vec<T> {
        let slots: Vec<usize> = group
            .range(self.slot_count())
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

/// ⭐ **`R4c`: КТО решает, уходит ли запись сущности, когда тело гибнет.**
///
/// ⛔ Правило не «всегда удалять», а **«спросить стратегию гибели»**.
/// `[ДИЗ 0x518C04..0x518C16]` — `sub_518BC0` («сущность выбывает») берёт объект по полю
/// `начинка+0x2C`, зовёт его **слот 3** и кладёт ответ в `bl`:
///
/// ```text
/// 0x518c04  mov  ecx, [esi + 0x2c]     ; обработчик = стратегия гибели
/// 0x518c07  test ecx, ecx / je         ; нет обработчика -> итог остаётся ложью
/// 0x518c0b  mov  eax, [ecx]            ; таблица методов
/// 0x518c0e  push dword [esi + 0x1c]    ; сама сущность
/// 0x518c11  mov  eax, [eax + 0xc]      ; +0xC = СЛОТ 3
/// 0x518c14  call eax
/// 0x518c16  mov  bl, al                ; итог = ответ слота 3
/// ```
///
/// и `[ДИЗ 0x518C28..0x518C63]` — `test bl,bl; je выход`, а при ненулевом
/// `mov ecx, 0x70F648; call 0x51F590`, то есть обнуление слота реестра плюс удаляющий деструктор.
///
/// # Четыре стратегии и их ответы
///
/// Слоты 3 всех четырёх таблиц прочитаны до `ret`
/// (`docs/audit/2026-08-23-registry-04-death.md` §6.1):
///
/// | стратегия | слот 3 | ответ | доказательство |
/// |---|---|---|---|
/// | [`Self::Human`] | `sub_582180` | **1** | `[ДИЗ 0x5823BB: mov al,1]` — единственное присваивание `al` на всю функцию, единственный `ret 8` на `0x5823CE` |
/// | [`Self::Trader`] | `sub_5823E0` | **1** | `[ДИЗ 0x5824DB: mov al,1]`, единственный `ret 8` на `0x5824EC` |
/// | [`Self::Vehicle`] | `sub_5824F0` | **1** | `[ДИЗ 0x5826AB: mov al,1]`, единственный `ret 8` на `0x5826BE` |
/// | [`Self::FeralCar`] | `sub_582050` | **0** | `[ДИЗ 0x582164: xor al,al]`, единственный `ret 8` на `0x582175`, `mov al` в теле НЕТ ни одного |
///
/// ⇒ механизм «согласия» — не декорация: в стоковом бинарнике есть ровно один обработчик, который
/// отказывает, и такая сущность после гибели **остаётся в реестре** — с целой наглядной частью, в
/// позе смерти.
///
/// # Кто какую стратегию несёт
///
/// `[ДИЗ 0x514EDE, 0x514F03, 0x514F08, 0x514F22]` — фабрика человека `sub_514E90` кладёт стратегию
/// в поле сущности при СОЗДАНИИ: `push 0` (вид стратегии), `call 0x5806C0` (фабрика стратегий),
/// `mov [esi + 0x2c], ebx`. Фабрику стратегий зовут ровно четверо `[ДАН, граф вызовов]`:
/// `sub_514E90` (человек), `sub_5156A0` (торговец), `sub_5157D0` (техника) и `sub_596E20`.
/// Первые три — те же три фабрики `EntityBuilder`, что раздают вид записи
/// ([`super::spawn_runtime::entity_word_for`]), поэтому и здесь стратегия берётся от секции
/// расстановки: [`super::spawn_runtime::death_strategy_for`].
///
/// ⭐ **`R4e`: соответствие «фабрика → стратегия» снято дизассемблером у ВСЕХ ТРЁХ.**
/// `[ДИЗ 0x514F03: push 0]` человек (`sub_514E90`), `[ДИЗ 0x5156F2: push 1]` торговец
/// (`sub_5156A0`), `[ДИЗ 0x515864: push 2]` техника (`sub_5157D0`) — и у каждого следом
/// `call 0x5806C0`. Сама фабрика — таблица переходов: `[ДИЗ 0x5806C6: cmp eax, 3]`,
/// `[ДИЗ 0x5806CB: jmp dword [eax*4 + 0x580730]]`, а по `0x580730` лежат четыре адреса
/// `0x5806D2 / 0x5806E8 / 0x5806FE / 0x580714`, и каждый пишет свою таблицу методов:
/// `[ДИЗ 0x5806E0: mov [eax], 0x694764]`, `[ДИЗ 0x5806F6: 0x694808]`,
/// `[ДИЗ 0x58070C: 0x6947AC]`, `[ДИЗ 0x580722: 0x694858]`. Прежняя оговорка «взято из псевдокода»
/// снята: она была ложной, проверка стоит минуту.
///
/// # ⛔ [`Self::FeralCar`] порт никому НЕ раздаёт, и это названо, а не спрятано
///
/// Четвёртую стратегию **подменяют на живой сущности**: `sub_51FB70(начинка, стратегия)` —
/// «удалить старую, записать новую» в то же поле `начинка+0x2C` `[ПСК 0x51FB70]`, и единственный,
/// кто зовёт `sub_5806C0(3)`, — `sub_596E20` `[ДАН, граф вызовов]`, которого зовут разборщики
/// ключевых слов поведения (`nonstop`, `a_bot`, `t_bot`, `r_bot`, `fixednpc`, …).
///
/// **Какому ключевому слову это соответствует, разведкой НЕ установлено** — отчёт подписывает это
/// как `[ВЫВ]` по соседству строк и сам же оговаривает: «Соседство строк — не доказательство
/// назначения; проверять надо по данным уровней» (§Сомнения 5). Выбрать писателя здесь значило бы
/// решить за разведку (запрет 2 регламента), поэтому порт стратегию заводит, ответ её переносит,
/// а раздаёт её только шов проверок. Расхождение записано в
/// `crates/kdgame/oracle/KNOWN_DIVERGENCES.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DeathStrategy {
    /// `StrategyDetail::HumanDeathStrategy`, таблица `0x694764`.
    Human,
    /// `StrategyDetail::TraderDeathStrategy`, таблица `0x694808`.
    Trader,
    /// `StrategyDetail::VehicleDeathStrategy`, таблица `0x6947AC`.
    Vehicle,
    /// `StrategyDetail::FeralCarDeathStrategy`, таблица `0x694858` — единственная, что отказывает.
    FeralCar,
}

impl DeathStrategy {
    /// Ответ слота 3: **уходит ли запись из реестра**, когда это тело гибнет.
    ///
    /// Таблица ответов и её доказательства — в доке [`DeathStrategy`].
    #[must_use]
    pub const fn erases_the_registry_entry(self) -> bool {
        match self {
            Self::Human | Self::Trader | Self::Vehicle => true,
            Self::FeralCar => false,
        }
    }
}

/// What becomes of the body itself once its inventory is empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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

/// ⭐ **`R4b`: у трупа появляется свой дом, потому что запись сущности его не переживёт.**
///
/// `[ДИЗ 0x518C5B..0x518C63]` на пути смерти между `push dword [esi+0x1c]` и `call 0x51f590` нет
/// НИ ОДНОЙ инструкции: узел показа со сцены не снимается. У двух других путей удаления
/// (`sub_50B960`, `sub_5C6960`) на этом самом месте стоит `sub_546430`, то есть «освободить место
/// в складе сцены», — а у смерти его нет.
/// `[ДИЗ 0x545AD0..0x545B5D]` разрушитель `GraphHuman` это место тоже не освобождает: во всех его
/// 141 байте обращения к `[esi+4]` (номер места в складе) нет ни одного.
/// `[ДИЗ 0x5823B0..0x5823B9]` вместо этого наглядной части велят играть движение №3
/// (`mov eax,[ebx]; push 3; mov eax,[eax+0x18]; call eax`).
///
/// ⇒ **труп у оригинала — не сущность, а осиротевший узел показа**: сама сущность уничтожена
/// (`sub_51F590` обнуляет слот и зовёт удаляющий деструктор), а объект показа остаётся жить в
/// складе сцены сам по себе, застыв на движении смерти. Разбор целиком —
/// `docs/audit/2026-08-23-registry-04-death.md` §3.2.
///
/// # Что дом несёт, и почему ровно это
///
/// Дом несёт ТОЛЬКО показ, потому что у оригинала после смерти больше ничего и не остаётся.
/// Перепись читателей мёртвого тела (шаг 1 задания) дала два вида мест:
///
/// * **логические** — сторона, имя, гекс, здоровье, очки хода, склад, занятость клетки. Все они
///   у порта читаются обходом общего списка, а у оригинала такого чтения нет вовсе: его список
///   трупа не содержит. Эти читатели перестанут видеть труп вместе со снятием записи (`R4c`), и
///   класть их поля сюда значило бы сохранить порту то, чего у движка нет;
/// * **показ** — ровно три разовых пуша, которые порт обязан переустанавливать после КАЖДОЙ
///   пересборки уровня (`GameScene::all_body_transforms`, `..._stance_pools`, `..._held_kinds`;
///   пересборку гоняет `Scripts/acts/_bus_turn.act` каждый ход на `china_town`). Они ходят
///   обходом общего списка и потому исчезнут вместе с записью — а фигура трупа при этом уедет
///   туда, где тело стояло при ЗАГРУЗКЕ. Вот их дом и несёт.
///
/// Полезная нагрузка оставлена параметром `D` по той же причине, что и у [`WorldDrops`]: сама
/// логика про отрисовку ничего не знает, состав показа вселяет сюда `crate::level::scene`.
///
/// # ⚠️ Номер ПЕРЕИСПОЛЬЗУЕТСЯ, поэтому дом — СПИСОК, а не таблица по номеру
///
/// `[ДИЗ 0x516EB7..0x516ECC]` добавление отдаёт первый свободный слот начиная с единицы, метки
/// поколения нет ни одного бита ⇒ освободившийся номер достаётся следующему созданному телу.
///
/// У оригинала спутать труп с новым жильцом нельзя ПО УСТРОЙСТВУ: труп лежит не в реестре
/// сущностей, а в складе сцены, и у того своя независимая нумерация — `sub_401460` кладёт объект
/// показа в первую дырку СВОЕГО массива и возвращает её номер `[ПСК 0x401460]`. Отчёт разведки
/// §3.3 называет это прямо: «три независимых списка, три независимых нумерации».
///
/// ⇒ здесь то же самое выражено списком: [`Corpse::was_number`] — это ПАМЯТЬ о прежнем номере
/// тела, а не ключ. Положить по нему нечего, перезаписать им нечего, и новое тело, получившее тот
/// же номер, лежащий труп не трогает и не заслоняет.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Corpse<D> {
    was_number: usize,
    display: D,
}

impl<D> Corpse<D> {
    /// Номер сущности, который это тело носило ПРИ ЖИЗНИ. Память, не ключ — см. доку [`Corpses`].
    #[must_use]
    pub const fn was_number(&self) -> usize {
        self.was_number
    }

    /// Показ трупа — то единственное, что от него осталось.
    #[must_use]
    pub const fn display(&self) -> &D {
        &self.display
    }

    /// [`Corpse::display`] на запись: список рисуемых тел плотный, и его сдвиг обязан доходить и
    /// до трупа (`GameScene::undraw_bodies`).
    pub fn display_mut(&mut self) -> &mut D {
        &mut self.display
    }
}

/// Все трупы карты — склад сцены оригинала с той стороны, с которой он виден порту.
///
/// Устройство, доказательства и разбор «почему список, а не таблица по номеру» — в доке
/// [`Corpse`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Corpses<D> {
    entries: Vec<Corpse<D>>,
}

impl<D> Default for Corpses<D> {
    fn default() -> Self {
        Self::new()
    }
}

impl<D> Corpses<D> {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Положить труп, вернув его место в этом списке.
    ///
    /// ⛔ Дырок здесь нет и переиспользования места нет: у оригинала место в складе сцены после
    /// смерти НЕ освобождается вовсе (`[ДИЗ 0x545AD0..0x545B5D]`), поэтому и заново оно никому не
    /// достаётся. Отчёт §«что осталось не прочитано»: либо склад пересоздаётся на уровень, либо
    /// места копятся до конца запуска; у порта дом живёт ровно одну карту.
    pub fn lay(&mut self, was_number: usize, display: D) -> usize {
        self.entries.push(Corpse {
            was_number,
            display,
        });
        self.entries.len() - 1
    }

    /// Сколько трупов лежит на карте.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Все трупы в порядке гибели.
    pub fn iter(&self) -> impl Iterator<Item = &Corpse<D>> {
        self.entries.iter()
    }

    /// [`Corpses::iter`] на запись.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut Corpse<D>> {
        self.entries.iter_mut()
    }

    /// Трупы, лежащие под прежним номером `number` — их может быть НЕСКОЛЬКО, и это не сбой:
    /// освободившийся номер выдаётся заново, так что за одну карту под ним может погибнуть не
    /// одно тело.
    pub fn of_number(&self, number: usize) -> impl Iterator<Item = &Corpse<D>> {
        self.entries
            .iter()
            .filter(move |corpse| corpse.was_number == number)
    }
}

/// Whether a sign draw pushes its offset to the negative side.
///
/// `sub_546160` compares with `comiss` against [`DROP_SIGN_THRESHOLD`] and skips the negation on
/// `jbe`, so the threshold itself does NOT flip: the test is strictly below, not at-or-below.
#[must_use]
pub fn sign_flips(draw: f32) -> bool {
    draw < DROP_SIGN_THRESHOLD
}

/// `sub_546160`'s scatter: where ONE dropped item lands, given the centre of the hex it fell on.
///
/// Four draws off `rng`, in the original's own order -- both magnitudes first, then both signs (see
/// the module doc). Height is copied through untouched. The arithmetic is done in `f32` because the
/// original's is: `mulss`, then `xorps` with a sign mask, then `addss`.
pub fn scatter_drop(hex_centre: [f32; 3], rng: &mut Lehmer) -> [f32; 3] {
    let magnitude_x = rng.next_f32() * DROP_SCATTER;
    let magnitude_y = rng.next_f32() * DROP_SCATTER;
    let offset_x = if sign_flips(rng.next_f32()) {
        -magnitude_x
    } else {
        magnitude_x
    };
    let offset_y = if sign_flips(rng.next_f32()) {
        -magnitude_y
    } else {
        magnitude_y
    };
    [
        hex_centre[0] + offset_x,
        hex_centre[1] + offset_y,
        hex_centre[2],
    ]
}

/// One item lying on the ground, as `sub_53DD60` records it: the item, and where it landed.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GroundItem<T> {
    pub item: T,
    pub position: [f32; 3],
}

/// The world's registry of dropped things -- `sub_53DD60` over the global at `dword_70FD10`.
///
/// A vector with holes rather than a compacting list: removing an item leaves its entry free, and
/// the next drop REUSES the earliest free entry before the vector is allowed to grow. That is what
/// makes the returned index meaningful, and the original writes it back into the item itself.
/// ⭐ KDR-147 P9 волна 2: serde — разбросанное по полу (дроп с трупа/с рук) едет в сейве
/// целиком, ВМЕСТЕ С ДЫРКАМИ: записи с `None` держат индексы повторных дропов (`add`
/// переиспользует ближайшую дырку — lossy-восстановление сдвинуло бы индексы).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorldDrops<T> {
    entries: Vec<Option<GroundItem<T>>>,
}

impl<T> Default for WorldDrops<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> WorldDrops<T> {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Put an item on the ground, returning the registry index it took -- the earliest free entry,
    /// or a fresh one at the end.
    pub fn add(&mut self, item: T, position: [f32; 3]) -> usize {
        let ground = GroundItem { item, position };
        match self.entries.iter().position(Option::is_none) {
            Some(free) => {
                self.entries[free] = Some(ground);
                free
            }
            None => {
                self.entries.push(Some(ground));
                self.entries.len() - 1
            }
        }
    }

    /// Pick an item back up, freeing its entry for the next drop to reuse.
    pub fn take(&mut self, index: usize) -> Option<GroundItem<T>> {
        self.entries.get_mut(index).and_then(Option::take)
    }

    #[must_use]
    pub fn get(&self, index: usize) -> Option<&GroundItem<T>> {
        self.entries.get(index).and_then(Option::as_ref)
    }

    /// How many entries the vector holds, holes included -- the original's `(end - begin) / 8`.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Every item actually lying on the ground, with its index. Holes are skipped.
    pub fn iter(&self) -> impl Iterator<Item = (usize, &GroundItem<T>)> {
        self.entries
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| entry.as_ref().map(|ground| (index, ground)))
    }
}

/// The whole of a body's death: empty its storage, then put what survived on the ground around
/// `hex_centre`, one [`scatter_drop`] per item.
///
/// Returns the registry indices of the dropped items, in drop order, alongside the implants that
/// were destroyed instead -- destroyed items never touch `world`, and cost no draws.
pub fn die_over_hex<T>(
    inventory: &mut Inventory<T>,
    world: &mut WorldDrops<T>,
    hex_centre: [f32; 3],
    rng: &mut Lehmer,
) -> (Vec<T>, Vec<usize>) {
    let spoils = strip_on_death(inventory);
    let indices = spoils
        .dropped
        .into_iter()
        .map(|item| {
            let position = scatter_drop(hex_centre, rng);
            world.add(item, position)
        })
        .collect();
    (spoils.destroyed, indices)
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
        assert_eq!(inventory.slot_count(), FIXED_SLOTS);
        assert!(inventory.is_empty_of_items());
        // "No items" is not "no slots": every one of the 22 is there, just free.
        assert_eq!(inventory.iter_group(Group::Everything).count(), 0);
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
        assert_eq!(inventory.slot_count(), FIXED_SLOTS + 1);
        assert_eq!(inventory.insert(Group::Backpack, "second"), Ok(23));
        assert_eq!(inventory.slot_count(), FIXED_SLOTS + 2);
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
        assert_eq!(inventory.slot_count(), FIXED_SLOTS + 2);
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
        assert!(
            !inventory.is_empty_of_items(),
            "a loaded body carries items"
        );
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
        assert_eq!(inventory.slot_count(), FIXED_SLOTS + 3);
        let spoils = strip_on_death(&mut inventory);
        assert_eq!(spoils.dropped, vec!["a", "b", "c"]);
    }

    /// [`Inventory::place`] refuses an index past the end rather than growing the vector, handing
    /// the item straight back.
    #[test]
    fn place_refuses_a_slot_past_the_end() {
        let mut inventory: Inventory<&str> = Inventory::new();
        assert_eq!(inventory.place(FIXED_SLOTS, "nowhere"), Some("nowhere"));
        assert_eq!(inventory.slot_count(), FIXED_SLOTS);
    }

    /// ⭐ **`R4c`: ответ стратегии гибели — ЛОГИЧЕСКИЙ, а не правило.**
    ///
    /// Красная и на «всегда удалять» (тогда `FeralCar` отвечает `true`), и на «никогда не
    /// удалять» (тогда три остальные отвечают `false`). Обе мутации ловятся здесь, а не только на
    /// настоящей карте.
    #[test]
    fn the_death_strategy_answers_and_exactly_one_of_the_four_refuses() {
        assert!(DeathStrategy::Human.erases_the_registry_entry());
        assert!(DeathStrategy::Trader.erases_the_registry_entry());
        assert!(DeathStrategy::Vehicle.erases_the_registry_entry());
        assert!(
            !DeathStrategy::FeralCar.erases_the_registry_entry(),
            "sub_582050 отвечает 0 [ДИЗ 0x582164: xor al,al] -- такая сущность ОСТАЁТСЯ в реестре"
        );
        // Отказ ровно один: «всегда удалять» и «никогда не удалять» здесь одинаково красные.
        let all = [
            DeathStrategy::Human,
            DeathStrategy::Trader,
            DeathStrategy::Vehicle,
            DeathStrategy::FeralCar,
        ];
        assert_eq!(
            all.iter()
                .filter(|strategy| strategy.erases_the_registry_entry())
                .count(),
            3
        );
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

    /// Both scatter constants are the dwords in the binary, pinned by BITS so a decimal literal
    /// that merely rounds near them would fail.
    #[test]
    fn the_scatter_constants_are_the_dwords_in_the_binary() {
        assert_eq!(DROP_SCATTER.to_bits(), 0x3EE6_6666);
        assert_eq!(DROP_SIGN_THRESHOLD.to_bits(), 0x3F00_0000);
    }

    /// A drop stays inside the `0.9 x 0.9` square around the hex centre, and never moves in z.
    #[test]
    fn a_drop_lands_within_the_scatter_square_at_hex_height() {
        let mut rng = Lehmer::new(99);
        let centre = [10.0, -4.0, 2.5];
        for _ in 0..500 {
            let landed = scatter_drop(centre, &mut rng);
            assert!((landed[0] - centre[0]).abs() <= DROP_SCATTER);
            assert!((landed[1] - centre[1]).abs() <= DROP_SCATTER);
            assert_eq!(landed[2], centre[2]);
        }
    }

    /// Exactly four draws per item, in the original's order: magnitude x, magnitude y, sign x,
    /// sign y. Reproduced by hand off an identically seeded stream -- a mutation that reorders the
    /// draws, or spends a fifth, moves the result.
    #[test]
    fn the_scatter_spends_four_draws_in_the_originals_order() {
        let mut rng = Lehmer::new(4242);
        let landed = scatter_drop([0.0, 0.0, 0.0], &mut rng);

        let mut mirror = Lehmer::new(4242);
        let magnitude_x = mirror.next_f32() * DROP_SCATTER;
        let magnitude_y = mirror.next_f32() * DROP_SCATTER;
        let sign_x = mirror.next_f32();
        let sign_y = mirror.next_f32();
        let expected_x = if sign_flips(sign_x) {
            -magnitude_x
        } else {
            magnitude_x
        };
        let expected_y = if sign_flips(sign_y) {
            -magnitude_y
        } else {
            magnitude_y
        };
        assert_eq!(landed, [expected_x, expected_y, 0.0]);

        // Four draws consumed and no more: the two streams stay in step afterwards.
        assert_eq!(rng.next_f32(), mirror.next_f32());
    }

    /// Both signs are actually reachable -- a mutation pinning one branch would fail here.
    #[test]
    fn the_scatter_reaches_both_sides_of_the_hex() {
        let mut rng = Lehmer::new(7);
        let mut left = false;
        let mut right = false;
        for _ in 0..200 {
            let landed = scatter_drop([0.0, 0.0, 0.0], &mut rng);
            if landed[0] < 0.0 {
                left = true;
            }
            if landed[0] > 0.0 {
                right = true;
            }
        }
        assert!(left && right, "left {left}, right {right}");
    }

    /// The threshold is exclusive below, matching `comiss` + `jbe`: a draw of exactly `0.5` does
    /// NOT flip, the ulp below it does, and the whole upper half does not. Checked on the rule
    /// itself, since no seed is guaranteed to hand out an exact `0.5`.
    #[test]
    fn only_a_draw_strictly_below_the_threshold_flips_the_sign() {
        assert!(!sign_flips(DROP_SIGN_THRESHOLD));
        assert!(sign_flips(f32::from_bits(
            DROP_SIGN_THRESHOLD.to_bits() - 1
        )));
        assert!(sign_flips(0.0));
        assert!(!sign_flips(1.0));
    }

    /// The registry appends while it has no holes.
    #[test]
    fn world_drops_append_in_order() {
        let mut world = WorldDrops::new();
        assert!(world.is_empty());
        assert_eq!(world.add("a", [0.0; 3]), 0);
        assert!(!world.is_empty());
        assert_eq!(world.add("b", [1.0; 3]), 1);
        assert_eq!(world.len(), 2);
        assert_eq!(world.get(1).map(|ground| ground.item), Some("b"));
    }

    /// Picking an item up leaves a hole, and the next drop takes the EARLIEST hole rather than the
    /// end -- `sub_53DD60` scans from the beginning before it grows the vector.
    #[test]
    fn world_drops_reuse_the_earliest_hole_before_growing() {
        let mut world = WorldDrops::new();
        for name in ["a", "b", "c"] {
            world.add(name, [0.0; 3]);
        }
        assert_eq!(world.take(2).map(|ground| ground.item), Some("c"));
        assert_eq!(world.take(0).map(|ground| ground.item), Some("a"));
        assert_eq!(world.add("d", [0.0; 3]), 0);
        assert_eq!(world.add("e", [0.0; 3]), 2);
        assert_eq!(world.add("f", [0.0; 3]), 3);
        assert_eq!(world.len(), 4);
    }

    /// Taking the same entry twice, or one past the end, is `None` rather than a panic.
    #[test]
    fn taking_a_free_or_missing_entry_is_none() {
        let mut world = WorldDrops::new();
        world.add("a", [0.0; 3]);
        assert!(world.take(0).is_some());
        assert!(world.take(0).is_none());
        assert!(world.take(9).is_none());
    }

    /// Iteration skips holes and reports the surviving indices.
    #[test]
    fn world_drop_iteration_skips_holes() {
        let mut world = WorldDrops::new();
        for name in ["a", "b", "c"] {
            world.add(name, [0.0; 3]);
        }
        world.take(1);
        let seen: Vec<(usize, &str)> = world
            .iter()
            .map(|(index, ground)| (index, ground.item))
            .collect();
        assert_eq!(seen, vec![(0, "a"), (2, "c")]);
    }

    /// Death end to end: the implants are destroyed and cost no draws, everything else reaches the
    /// ground around the corpse's hex.
    #[test]
    fn dying_over_a_hex_scatters_the_drops_and_burns_four_draws_each() {
        let mut inventory = loaded_body();
        let mut world = WorldDrops::new();
        let mut rng = Lehmer::new(2026);
        let centre = [5.0, 6.0, 1.0];

        let (destroyed, indices) = die_over_hex(&mut inventory, &mut world, centre, &mut rng);

        assert_eq!(destroyed, vec!["electric_implant"]);
        assert_eq!(indices, vec![0, 1, 2, 3, 4, 5]);
        assert_eq!(world.iter().count(), 6);
        assert!(world
            .iter()
            .all(
                |(_, ground)| (ground.position[0] - centre[0]).abs() <= DROP_SCATTER
                    && ground.position[2] == centre[2]
            ));

        // Six dropped items, four draws each, and the implant spent none.
        let mut mirror = Lehmer::new(2026);
        for _ in 0..24 {
            let _ = mirror.next_f32();
        }
        assert_eq!(rng.next_f32(), mirror.next_f32());
    }

    /// ⭐ `R4b`: труп ложится в дом со своим прежним номером, и номер этот — память, а не ключ.
    #[test]
    fn a_corpse_remembers_the_number_it_had_while_alive() {
        let mut corpses: Corpses<&str> = Corpses::new();
        assert!(corpses.is_empty());
        assert_eq!(corpses.lay(7, "hacker"), 0);
        assert_eq!(corpses.lay(3, "gaper"), 1);
        assert_eq!(corpses.len(), 2);
        assert!(!corpses.is_empty());
        let laid: Vec<(usize, &str)> = corpses
            .iter()
            .map(|corpse| (corpse.was_number(), *corpse.display()))
            .collect();
        assert_eq!(laid, vec![(7, "hacker"), (3, "gaper")]);
    }

    /// ⭐ `R4b`, тест 4: труп ПЕРЕЖИВАЕТ выдачу его прежнего номера новому телу.
    ///
    /// Реализация, которая держала бы дом отображением «номер → труп», здесь красная двумя
    /// способами: второй труп под номером `7` затёр бы первого, а живое тело, получившее `7`,
    /// спуталось бы с обоими.
    #[test]
    fn a_reused_number_neither_displaces_a_corpse_nor_merges_with_it() {
        let mut corpses: Corpses<&str> = Corpses::new();
        corpses.lay(7, "hacker");
        // Слот 7 освободился и достался новому телу; оно погибло следующим — тот же номер.
        corpses.lay(7, "new_tenant");
        corpses.lay(9, "gaper");
        assert_eq!(corpses.len(), 3, "ни один труп не затёрт");
        let under_seven: Vec<&str> = corpses
            .of_number(7)
            .map(|corpse| *corpse.display())
            .collect();
        assert_eq!(under_seven, vec!["hacker", "new_tenant"]);
        assert_eq!(corpses.of_number(9).count(), 1);
        assert_eq!(corpses.of_number(8).count(), 0, "под 8 никто не гиб");
    }

    /// Показ трупа правится НА МЕСТЕ: список рисуемых тел плотный, и его сдвиг обязан доходить
    /// до трупа тоже.
    #[test]
    fn a_corpses_display_can_be_edited_in_place() {
        let mut corpses: Corpses<usize> = Corpses::new();
        corpses.lay(7, 4);
        corpses.lay(3, 9);
        for corpse in corpses.iter_mut() {
            *corpse.display_mut() -= 1;
        }
        let shifted: Vec<usize> = corpses.iter().map(|corpse| *corpse.display()).collect();
        assert_eq!(shifted, vec![3, 8]);
        // Номера при этом не тронуты: сдвигается показ, а не память о номере.
        let numbers: Vec<usize> = corpses.iter().map(Corpse::was_number).collect();
        assert_eq!(numbers, vec![7, 3]);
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
