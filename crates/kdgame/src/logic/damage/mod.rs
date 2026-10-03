//! Turning a weapon's damage number into points off a body's HP -- the pipeline
//! `sub_584D60` runs, one slot at a time, through `sub_584750` and then `sub_5844B0`.
//!
//! # The order matters, and it is proven
//!
//! Three things scale a damage figure before it reaches the pool, and they do NOT commute with the
//! truncation at the end, so the order is part of the behaviour:
//!
//! 1. **Armour**, by hit zone, times a rear multiplier when the shot came from behind
//!    (`sub_537790`, called twice by `sub_584750` and multiplied together).
//! 2. **Distance falloff**: `amount - distance * coefficient / 10.0` (`sub_527130`; the `10.0f`
//!    verified at VA `0x703F0C`, bytes `00 00 20 41`).
//! 3. The product is **clamped into `[0, 1e10]`** -- still inside `sub_584750`.
//! 4. Only then does `sub_5844B0` apply **resistance**, and only for three of the seven damage
//!    types.
//!
//! Resistance therefore bites on an amount armour and range have already reduced, never on the raw
//! table figure.
//!
//! # Resistance is a percentage, truncated, and NOT clamped
//!
//! `adj = (int)trunc(amount * (1.0f - resist * 0.01f))` -- both constants read from the raw PE
//! (`1.0f` at VA `0x68210C`, `0.01f` at VA `0x6822EC`), and the truncation is `cvttss2si`, toward
//! zero rather than a round or a floor. There is no clamp on the multiplier or on the result.
//!
//! That missing clamp is REACHABLE, which is the interesting part. `people.txt`'s own resistance
//! columns top out at `100`, but the original's resistance getters sum TWO fields -- the base and an
//! equipment bonus -- and `equipment.txt` ships implants that add to exactly the three resisted
//! flavours (`antishocker` +45 shock, `thermoregulator` +45 flame, `electric_implant` +90 electric).
//! Measured across the 166 shipped rows, one implant pushes the total past `100` for 23 bodies on
//! shock, 22 on flame and 33 on electric; at the extreme, `motty` reaches `190` electric, a
//! multiplier of `-0.90`, so an electric hit HEALS that body for nine tenths of what was dealt.
//! [`resisted`] reproduces this rather than clamping it away -- the port's standing rule is to
//! behave like the original, not to fix it. The implant side itself is not wired yet; this
//! module takes the already-summed resistance as its input.
//!
//! # A shot carries THREE damage slots, and they are not applied alike
//!
//! [`shot_slots`] builds them and [`apply_block`] runs them, both documented against the original's
//! own code. The short version: `weapon.basic + ammo.basic` typed by the CARTRIDGE goes straight to
//! the HP pool unresisted, while `weapon.additional` and `ammo.additional` each go through
//! [`route`] with their own type. Only the physical flavours reach the running total that decides
//! the tear-apart threshold and the hit reaction.
//!
//! # What this module deliberately does not do
//!
//! Two of the seven damage types do not reach HP at all: `shock` (2) goes to one pool this port does
//! not model, `electric` (4) to two more. [`DamageOutcome`] says so explicitly instead of quietly
//! routing them into health, which would invent damage the original never deals there.
//!
//! # Which armour column a zone reads -- settled, in `hit_zone.rs`
//!
//! `sub_537790` switches a zone code onto four armour fields (`+0x74`, `+0x6C`, `+0x78`, `+0x70`)
//! and `armors.txt` has exactly four zone columns. This module still names its zones after the
//! columns rather than after the numbers, but the numbering is no longer unrecovered:
//! [`super::hit_zone`] carries it (`1` head, `2` body, `3` hands, `4` legs) together with the two
//! independent chains that agree on it -- the zone roll `sub_584AF0` hands out its codes in the
//! order `1, 3, 4, 2` as the roll rises [disassembled, `0x584AF0..0x584B53`], and the `armors.txt`
//! loader `sub_53E580` fills the record's fields in file order `body -> legs -> hands -> head`,
//! i.e. `+108, +112, +120, +116`, matching the shipped header. [`super::hit_zone::zone_code`] is
//! that correspondence; nothing here needs to restate it.
//!
//! # Armour protects against ONE damage type and no other
//!
//! Before `sub_537790` looks at the zone at all it compares the armour row's own `type` column
//! against the type of the damage slot it is scaling, and returns `0.0` when they differ
//! [disassembled, `0x537793` `mov ecx,[ecx+0x10]` / `0x537796` `mov eax,[ecx+0x68]` / `0x537799`
//! `cmp eax,[ebp+8]` / `0x53779C` `je` / `0x53779E` `fldz` / `ret 0xC`].
//!
//! That `0.0` does NOT annul the hit. `sub_584750` starts a running factor at `1.0` [disassembled,
//! `0x584802` `movss xmm0,[0x68210C]`, and `0x68210C` reads `00 00 80 3F` = `1.0f`; stored to the
//! factor slot at `0x584812`] and overwrites it only when the returned value is non-zero
//! [disassembled, `0x58485B` `ucomiss xmm0,[0x682C0C]` -- `0x682C0C` reads `00 00 00 00` = `0.0f`
//! -- then `lahf` / `test ah,0x44` / `0x584866` `jnp` PAST the store; the second armour slot
//! repeats the same guard at `0x5848C7` and multiplies instead of assigning]. So a suit of the
//! wrong flavour leaves the slot at **full** damage: the shot lands as if on a bare body.
//!
//! The guard tests the RETURNED PRODUCT, not the type comparison, so an armour row whose zone
//! column (or `rear_amplify`) is literally `0.0` is skipped the same way and also lets the whole
//! hit through. No shipped row can reach it -- the smallest number in those five columns is `0.2`
//! [measured: `iconv -f cp1251 armors.txt | awk -F'\t' 'NR>1&&NF>10{print $8,$9,$10,$11,$12}' |
//! tr ' ' '\n' | sort -n | head -3` prints `0.2 0.2 0.2`] -- but a data overlay could, and
//! [`amount_after_armour_and_range`] reproduces it rather than special-casing the type check.
//!
//! How much this matters is data, not theory: the shipped `armors.txt` has 13 rows, 9 spelling
//! `type=strike` and 4 spelling `energy`, and NOT ONE spelling `shock`, `electric`, `explosive` or
//! `flame` [measured: `iconv -f cp1251 -t utf-8 armors.txt | awk -F'\t' 'NR>1&&NF>3{print $4}' |
//! sort | uniq -c` prints `4 energy`, `9 strike`]. Every point of those four flavours therefore
//! passes through every suit in the game unreduced, and an `energy` suit does nothing whatever
//! against bullets.
//!
//! # What `explosion_damage_base` really is: the threshold that tears a body apart
//!
//! It is NOT the damage an explosion deals. `sub_584D60` sums what all three damage slots actually
//! took off the body and then runs one comparison, disassembled at `0x584E74..0x584E9B`:
//!
//! ```text
//! total >= total * explosion_damage_factor + explosion_damage_base   ->   entity |= 0x200000
//! ```
//!
//! `explosion_damage_base` is the `unit_inv.txt` key (global `0x703F54`, shipped `70`, and `70.0f`
//! is also its compiled-in `.data` default). `explosion_damage_factor` is a SECOND key at global
//! `0x70FC44` that the shipped file **never has a row for**; the global lives in `.bss`, so it is
//! zero at runtime and the rule reduces to a flat `total >= 70` ([`EXPLOSION_DAMAGE_FACTOR`]).
//!
//! And `0x200000` is exactly the bit [`super::death::corpse_fate`] branches on. So the two halves
//! join up: **a body that loses 70 or more points in ONE damage event is blown apart** -- when it
//! then dies, `sub_546430` unregisters it from the scene instead of leaving a corpse, so there is no
//! body and no loot on the ground. That closes what the death path recorded as UNRESOLVED ("what
//! selects the bit"). [`tears_the_body_apart`] is the comparison.
//!
//! # The hit reaction, and what state `3` is one of
//!
//! Straight after the same comparison, a body that is still alive gets a state pushed at
//! `info->vtable[6]`: `cmp total, 40 / mov ecx, 4 / cmov g, 7`, so **over 40** points plays `7` and
//! anything less plays `4` ([`hit_reaction`]). Death pushes `3` through the same slot
//! (`sub_582180`), which is how we know `3` belongs to this family of state codes rather than being
//! a flag -- what each code renders is still unread.

use super::items::{AmmoInfo, ArmorInfo, DamageType, WeaponInfo};
use super::unit_inv::UnitInv;
use serde::{Deserialize, Serialize};

#[cfg(test)]
mod tests;

/// Where a shot landed. Named after `armors.txt`'s own four columns; the original's numeric zone
/// codes are [`super::hit_zone::zone_code`] (`1` head, `2` body, `3` hands, `4` legs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitZone {
    Body,
    Legs,
    Hands,
    Head,
}

impl HitZone {
    /// This zone's multiplier off an armour row. Below `1.0` protects; above `1.0` makes the hit
    /// worse, which the shipped rows do use (a head column of `1.5` is common).
    #[must_use]
    pub fn multiplier(self, armor: &ArmorInfo) -> f32 {
        match self {
            HitZone::Body => armor.body,
            HitZone::Legs => armor.legs,
            HitZone::Hands => armor.hands,
            HitZone::Head => armor.head,
        }
    }
}

/// The number `sub_537790`'s `cmp` actually compares -- the code each side was LOADED as, not the
/// spelling.
///
/// `armors.txt`'s `type` cell goes through `sub_52FB70`, whose fallthrough for a spelling its own
/// seven-way ladder does not list is `0`, the same number it returns for `none` [decompiler,
/// `sub_52FB70`: the tail reads `return sub_4048D0(a1, "explosive") ? 5 : 0`, and the `"none"` arm
/// returns the `compare` result, which is `0` on a match; string compares are outside the
/// "Hex-Rays lies about floats" risk class, so this one is not re-disassembled]. A damage slot's
/// own type is clamped to `0` the same way by its loader. So an unlisted spelling on EITHER side
/// reads as `none`, and [`DamageType::Unknown`] compares equal to [`DamageType::None`]
/// [inference, from those two loaders].
fn type_code(damage_type: DamageType) -> i32 {
    damage_type.code().unwrap_or(0)
}

/// Step 1: armour -- `sub_537790`. The type gate first, then the zone column, then `rear_amplify`.
///
/// Returns exactly `0.0` when the armour row's `type` column is not this slot's damage type
/// [disassembled, `0x537799` `cmp eax,[ebp+8]` / `0x53779C` `je` / `0x53779E` `fldz` / `ret 0xC`].
/// That zero means "this armour takes no part", NOT "no damage gets through": see the module doc,
/// and [`amount_after_armour_and_range`] for what the original's caller does with it.
#[must_use]
pub fn armour_multiplier(
    armor: &ArmorInfo,
    zone: HitZone,
    from_rear: bool,
    damage_type: DamageType,
) -> f32 {
    if type_code(DamageType::parse(&armor.armor_type)) != type_code(damage_type) {
        return 0.0;
    }
    let zoned = zone.multiplier(armor);
    if from_rear {
        zoned * armor.rear_amplify
    } else {
        zoned
    }
}

/// The divisor in the falloff term, `sub_527130`'s own `10.0f` (VA `0x703F0C`, bytes
/// `00 00 20 41`).
pub const FALLOFF_DIVISOR: f32 = 10.0;

/// Step 2: distance falloff, `amount - distance * coefficient / 10.0`.
///
/// The coefficient is the ammunition's additional-damage TYPE code travelling as a float:
/// `sub_5BA9C0` parks the pair (`sub_537780(info) = info+0x6C` = additional value/type) at
/// manager+48/+52, the bullet record and `sub_521550`'s descriptor carry the type unchanged,
/// `sub_584980` copies it into the damager, and `sub_584750` feeds it here. A `none` cartridge
/// therefore has no range falloff at all; the accessor is
/// [`crate::logic::attack::damage_falloff`]. (The `damage_falloff` column of `ammunition.txt`
/// is loaded by the tables but does NOT reach this term -- tracing found no second writer of
/// the damager's field.)
#[must_use]
pub fn after_falloff(amount: f32, distance: f32, coefficient: f32) -> f32 {
    amount - distance * coefficient / FALLOFF_DIVISOR
}

/// The upper end of `sub_584750`'s own clamp. The lower end is zero.
pub const AMOUNT_CEILING: f32 = 1e10;

/// Steps 1-3 together, in the original's order, ending at its `[0, 1e10]` clamp.
///
/// `damage_type` is this slot's own type, because armour that is not for it does not apply at all
/// (module doc). A slot the armour does not cover is scaled by `1.0`, not by `0.0`.
#[must_use]
pub fn amount_after_armour_and_range(
    base_damage: f32,
    damage_type: DamageType,
    armor: Option<&ArmorInfo>,
    zone: HitZone,
    from_rear: bool,
    distance: f32,
    falloff_coefficient: f32,
) -> f32 {
    let armoured = match armor {
        Some(armor) => {
            let factor = armour_multiplier(armor, zone, from_rear, damage_type);
            // `sub_584750`'s own guard, on the RETURNED VALUE rather than on the type comparison:
            // its running factor starts at `1.0` and a zero return never overwrites it
            // [disassembled, `0x58485B` `ucomiss` against the `0.0f` at `0x682C0C`, `0x584866`
            // `jnp` past the store]. Wrong-flavour armour therefore leaves the slot untouched.
            if factor != 0.0 {
                base_damage * factor
            } else {
                base_damage
            }
        }
        // The original has no unarmoured case: when the slot is empty `sub_584750` reads a
        // built-in `base` row instead (`sub_5349E0` into `dword_711028`, once), and `armors.txt`'s
        // `base` row is `type=strike` with columns `1.0 / 0.9 / 0.8 / 1.5` and `rear_amplify 2.0`
        // -- so a bare body takes MORE than the raw figure in the head and from behind, and
        // exactly the raw figure only in the body. the CALLER now substitutes
        // [`bare_body_armor`] for an empty slot, so this arm stays for callers that pass `None`
        // on purpose (the unit tests) and means "no scaling".
        None => base_damage,
    };
    after_falloff(armoured, distance, falloff_coefficient).clamp(0.0, AMOUNT_CEILING)
}

/// Step 4: resistance. `trunc(amount * (1 - resist/100))`, unclamped -- see the module doc.
///
/// `resistance` is the ALREADY SUMMED value (the `people.txt` base plus any equipment bonus), the
/// way the original's own getters return it.
#[must_use]
pub fn resisted(amount: f32, resistance: i32) -> i32 {
    (amount * (1.0 - resistance as f32 * 0.01)).trunc() as i32
}

/// A body's three resistance columns, already summed with whatever equipment adds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Resistances {
    pub shock: i32,
    pub electric: i32,
    pub flame: i32,
}

/// What a damage figure does once its type is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamageOutcome {
    /// Points to take off the body's HP pool. Negative means the resistance exceeded `100` and the
    /// hit HEALS -- reachable with an implant, see the module doc.
    Health(i32),
    /// `shock` (code 2) and `electric` (code 4) land in pools this port does not model at all
    /// (`pool+3`, and `pool+10`/`pool+13` respectively). Reported rather than silently folded into
    /// health.
    UnmodelledPool {
        damage_type: DamageType,
        amount: i32,
    },
    /// `none` (code 0), or a spelling the original's own table does not list.
    Nothing,
}

/// Routes an already-scaled amount by damage type, applying resistance to exactly the three
/// flavours the original resists -- `sub_5844B0`'s switch.
#[must_use]
pub fn route(amount: f32, damage_type: DamageType, resistances: Resistances) -> DamageOutcome {
    match damage_type {
        // 1, 3, 5 share one branch that never reads a resistance.
        DamageType::Strike | DamageType::Energy | DamageType::Explosive => {
            DamageOutcome::Health(amount.trunc() as i32)
        }
        // 6: HP, but resisted.
        DamageType::Flame => DamageOutcome::Health(resisted(amount, resistances.flame)),
        // 2 and 4: resisted too, but into pools this port has no model for.
        DamageType::Shock => DamageOutcome::UnmodelledPool {
            damage_type: DamageType::Shock,
            amount: resisted(amount, resistances.shock),
        },
        DamageType::Electric => DamageOutcome::UnmodelledPool {
            damage_type: DamageType::Electric,
            amount: resisted(amount, resistances.electric),
        },
        DamageType::None | DamageType::Unknown => DamageOutcome::Nothing,
    }
}

/// One `(amount, type)` pair of a damage block. `sub_5BA9C0` builds THREE of them for a shot and
/// `sub_584D60` consumes them one after another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DamageSlot {
    pub amount: i32,
    pub damage_type: DamageType,
}

impl DamageSlot {
    /// A slot the original skips entirely: `if (amount != 0 && type != 0)` guards every one of the
    /// three, and it is checked AFTER `sub_584750` has scaled the amount, not before.
    ///
    /// `type != 0` is the numeric code, and the parser's own clamp (`sub_523950`, `0..6`, anything
    /// else to `0`) makes [`DamageType::Unknown`] the same case as [`DamageType::None`] here.
    #[must_use]
    pub const fn is_skipped(&self) -> bool {
        self.amount == 0 || matches!(self.damage_type, DamageType::None | DamageType::Unknown)
    }
}

/// The three damage slots ONE SHOT carries -- `sub_5BA9C0`, recon note `0x5BA9C0`, disassembled at
/// `0x5BAA2C..0x5BAA92`:
///
/// ```text
/// slot 1: weapon.basic_damage + ammo.basic_damage, type = the AMMUNITION's basic type
/// slot 2: weapon.additional_damage,                type = the weapon's additional type
/// slot 3: ammo.additional_damage,                  type = the ammunition's additional type
/// ```
///
/// The sum in slot 1 is the ONLY addition in the whole block; the other two are separate
/// applications with their own type, each cut by its own resistance ([`apply_block`]).
///
/// ⚠️ **`weapon.basic_damage_type` takes no part in a shot at all** -- the base slot gets its type
/// from the cartridge. Reading it there is what left this port dealing no damage whatever with the
/// 22 of 49 shipped weapon rows whose column says `none`, `k16` among them: that rifle's own
/// `basic_damage` is `0` and every point it deals comes from `standart_army_shell`.
///
/// With no cartridge loaded the base slot keeps the weapon's own amount but has no type, so
/// [`DamageSlot::is_skipped`] drops it. That is this port's reading rather than a recovered branch:
/// the original reaches its ammunition record through `sub_516A10(weapon, 1)` and what that returns
/// for an empty weapon was not followed. No shipped `item_sets.txt` row spells a weapon without a
/// cartridge, so the case is unreachable from data.
///
/// Grenades are built by a DIFFERENT builder (`sub_5BABF0`, two pairs, third slot explicitly
/// zeroed) and do not come through here.
#[must_use]
pub fn shot_slots(weapon: &WeaponInfo, ammo: Option<&AmmoInfo>) -> [DamageSlot; 3] {
    [
        DamageSlot {
            amount: weapon.basic_damage + ammo.map_or(0, |a| a.basic_damage),
            damage_type: ammo.map_or(DamageType::None, |a| a.basic_damage_type),
        },
        DamageSlot {
            amount: weapon.additional_damage,
            damage_type: weapon.additional_damage_type,
        },
        DamageSlot {
            amount: ammo.map_or(0, |a| a.additional_damage),
            damage_type: ammo.map_or(DamageType::None, |a| a.additional_damage_type),
        },
    ]
}

/// Whether a slot's points reach the running total `sub_584D60` keeps -- the total that decides the
/// tear-apart threshold and the hit-reaction code, and NOTHING else.
///
/// This is `sub_5844B0`'s return value, and it is not "how much damage was dealt": the physical
/// branch returns the amount, while `shock`, `electric` and `flame` all return **zero** even though
/// flame has just taken its points off the HP pool. So a body burned for 90 is not torn apart, and
/// gets the light hit reaction, while a body struck for 41 gets the heavy one.
#[must_use]
pub const fn contributes_to_total(damage_type: DamageType) -> bool {
    matches!(
        damage_type,
        DamageType::Strike | DamageType::Energy | DamageType::Explosive
    )
}

/// What one slot did to the target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlotOutcome {
    pub damage_type: DamageType,
    /// The amount BEFORE armour, falloff and the clamp -- the raw figure the slot carried. Kept so
    /// the trace log can show `before -> after` and armour is visible per slot.
    pub base: i32,
    /// The amount after armour, falloff and the `[0, 1e10]` clamp, truncated to an integer the way
    /// `sub_584750` writes it back into the slot. `0` also means "this slot was skipped".
    pub scaled: i32,
    /// Where those points went.
    pub outcome: DamageOutcome,
    /// This slot's contribution to the block total -- see [`contributes_to_total`].
    pub counted: i32,
}

/// What a whole three-slot block did to the target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockOutcome {
    pub slots: [SlotOutcome; 3],
    /// Points to take off the HP pool, summed over the slots that reach it. Can be negative: an
    /// over-100 flame resistance heals (module doc).
    pub health_lost: i32,
    /// The original's `v42`: what [`tears_the_body_apart`] and [`hit_reaction`] are fed.
    pub total: i32,
}

/// Run a whole damage block against one body -- the numeric half of `sub_584D60`.
///
/// The three slots are NOT treated alike, and that asymmetry is the original's, read off
/// `sub_584D60`'s own body:
///
/// * every slot is first scaled by [`amount_after_armour_and_range`] (`sub_584750`), and only THEN
///   tested for `amount != 0 && type != 0`;
/// * **slot 1 never reaches `sub_5844B0`.** Its points come straight off the HP pool with no
///   resistance applied at all, whatever its type, and its amount is ASSIGNED to the running total;
/// * slots 2 and 3 go through [`route`] (`sub_5844B0`) -- resistance, and the three flavours that
///   land in pools this port does not model -- and ADD [`contributes_to_total`] to the total.
///
/// So the cartridge's base damage is unresisted while the same flavour in an additional slot is
/// resisted. That reads like a bug in the original; it is reproduced, not corrected.
///
/// ⚠️ **Two gates of the original are not modelled here.** `sub_584D60` applies slot 1 only when bit
/// `2` of the damager's flag byte is set, and `sub_5844B0` returns zero immediately unless the same
/// bit is set -- so the whole block is switched by one flag whose writer was not found. This port
/// assumes it set, which is what a shot that damages anything must mean. Quirk that follows in the
/// original and NOT here: with the bit clear, slot 1 still lands in the total, so a body could be
/// torn apart by damage it never took.
///
/// **Each slot is armoured by its OWN type.** `sub_537790` returns `0.0` unless the armour row's
/// `type` column is that slot's damage type, and `sub_584750` reads that zero as "no armour in
/// play", leaving the slot at full damage (module doc). So one shot can be cut down in slot 1 and
/// pass untouched in slots 2 and 3 -- which is the normal case, since the shipped suits are only
/// ever `strike` or `energy`.
///
/// The unarmoured fallback is the CALLER's duty since a scene passes
/// [`bare_body_armor`] (the `armors.txt` `base` line) for a target without a suit, exactly like
/// the original's `sub_584750` substitution. `None` here means "no scaling", which is what the
/// unit tests want.
pub fn apply_block(
    slots: [DamageSlot; 3],
    armor: Option<&ArmorInfo>,
    zone: HitZone,
    from_rear: bool,
    distance: f32,
    falloff_coefficient: f32,
    resistances: Resistances,
) -> BlockOutcome {
    // `sub_584750` runs on all three slots unconditionally, writing the scaled integer back.
    let scaled = slots.map(|slot| DamageSlot {
        amount: amount_after_armour_and_range(
            slot.amount as f32,
            // Each slot carries its own type INTO the armour step, which is where `sub_537790`
            // decides whether this suit is for it at all.
            slot.damage_type,
            armor,
            zone,
            from_rear,
            distance,
            falloff_coefficient,
        )
        .trunc() as i32,
        damage_type: slot.damage_type,
    });

    // Slot 1: straight to the pool, no resistance, and the total is assigned rather than added.
    let (first, mut total) = if scaled[0].is_skipped() {
        (
            SlotOutcome {
                damage_type: scaled[0].damage_type,
                base: slots[0].amount,
                scaled: scaled[0].amount,
                outcome: DamageOutcome::Nothing,
                counted: 0,
            },
            0,
        )
    } else {
        (
            SlotOutcome {
                damage_type: scaled[0].damage_type,
                base: slots[0].amount,
                scaled: scaled[0].amount,
                outcome: DamageOutcome::Health(scaled[0].amount),
                counted: scaled[0].amount,
            },
            scaled[0].amount,
        )
    };

    let mut health_lost = match first.outcome {
        DamageOutcome::Health(points) => points,
        _ => 0,
    };
    let mut out = [first; 3];

    // Slots 2 and 3: the type dispatcher, with resistance.
    for index in 1..3 {
        let slot = scaled[index];
        if slot.is_skipped() {
            out[index] = SlotOutcome {
                damage_type: slot.damage_type,
                base: slots[index].amount,
                scaled: slot.amount,
                outcome: DamageOutcome::Nothing,
                counted: 0,
            };
            continue;
        }
        let outcome = route(slot.amount as f32, slot.damage_type, resistances);
        let counted = if contributes_to_total(slot.damage_type) {
            slot.amount
        } else {
            0
        };
        total += counted;
        if let DamageOutcome::Health(points) = outcome {
            health_lost += points;
        }
        out[index] = SlotOutcome {
            damage_type: slot.damage_type,
            base: slots[index].amount,
            scaled: slot.amount,
            outcome,
            counted,
        };
    }

    BlockOutcome {
        slots: out,
        health_lost,
        total,
    }
}

/// `explosion_damage_factor`, the second term of the tear-apart rule (module doc).
///
/// Zero, and not a guess: the key exists in `sub_531020`'s reader chain and writes global
/// `0x70FC44`, but `Scripts/pol/unit_inv.txt` ships no row for it, the global sits in `.bss` (so the
/// image has no initialiser to read), and `sub_584D60` is its only other toucher. Nothing can put
/// anything else there. It is a named constant rather than an inlined `0.0` so that the rule below
/// still reads as the original's two-term comparison.
pub const EXPLOSION_DAMAGE_FACTOR: f32 = 0.0;

/// The state `info->vtable[6]` is pushed after a body takes damage and survives.
///
/// The numbers are the original's own; what each one renders was not read. [`super::death`]'s
/// `CorpseState` is `3` through the same slot.
///
/// Ранения (симптом владельца «фигурка не качается»): код едет в
/// [`attack::BulletResolved::reaction`] и читается `GameScene::apply_bullet_arrival` —
/// `Light` заказывает жертве строку `Hurt`, `Heavy` — строку `Fall` (переводчик кодов
/// `sub_545CF0`, см. `shoot_activity::anim_action`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitReaction {
    /// `4` -- up to and including 40 points.
    Light,
    /// `7` -- more than 40 points.
    Heavy,
}

impl HitReaction {
    /// The number the original pushes.
    #[must_use]
    pub const fn code(self) -> i32 {
        match self {
            HitReaction::Light => 4,
            HitReaction::Heavy => 7,
        }
    }
}

/// `cmp total, 40 / cmovg`: strictly MORE than 40 points is the heavy reaction (module doc).
#[must_use]
pub const fn hit_reaction(total_damage: i32) -> HitReaction {
    if total_damage > 40 {
        HitReaction::Heavy
    } else {
        HitReaction::Light
    }
}

/// Whether one damage event blows the body apart, setting `0x200000` -- the general two-term rule,
/// `total >= total * factor + base` (module doc).
///
/// Both terms are taken explicitly because only ONE of them is ever supplied by data: see
/// [`tears_the_body_apart`], which is the call a caller normally wants.
#[must_use]
pub fn tears_the_body_apart_with(total_damage: i32, base: f32, factor: f32) -> bool {
    // `cvtdq2ps` first, then one `mulss` and one `addss`, then `comiss` -- all single precision,
    // reproduced in the same order and width.
    let total = total_damage as f32;
    total >= total * factor + base
}

/// Whether one damage event blows the body apart, at the shipped constants: `total >= 70`.
///
/// Reads `explosion_damage_base` off the table and pairs it with [`EXPLOSION_DAMAGE_FACTOR`], which
/// no table can override. When this answers `true` the body carries [`super::death::VANISH_BIT`],
/// and dying with that bit set leaves no corpse and drops nothing.
#[must_use]
pub fn tears_the_body_apart(total_damage: i32, inv: &UnitInv) -> bool {
    tears_the_body_apart_with(
        total_damage,
        inv.explosion_damage_base,
        EXPLOSION_DAMAGE_FACTOR,
    )
}

/// The armour row the original substitutes when the target carries NO suit -- `armors.txt`'s own
/// `base` line.
///
/// `[ДИЗ 0x58475A..0x58476F]`: on `sub_584750`'s first run the guard `dword_711040 & 1` loads
/// `dword_711028 ← sub_5349E0("base")` once, and the record lookup
/// (`sub_520630`/`sub_520720`) falls back to `dword_711028` whenever the target's own armour slot
/// is empty. So the original has no unarmoured case at all: a bare body takes the `base` row's
/// zone multipliers.
///
/// `[ДАН armors.txt` `base`]`: `type=strike`, `body 1.0`, `legs 0.9`, `hands 0.8`, `head 1.5`,
/// `rear_amplify 2.0` -- a bare head takes HALF AGAIN the raw figure, and a shot from behind
/// doubles it.
///
/// This is a [ДАН]-copy of the shipped line rather than a table lookup so that a data overlay
/// which drops the `base` row cannot break the damage formula; the shipped row is what the
/// original's once-lazy load pins forever (the guard never reloads it).
#[must_use]
pub fn bare_body_armor() -> ArmorInfo {
    ArmorInfo {
        common: super::items::ItemCommon {
            sys_name: "base".to_owned(),
            name: String::new(),
            basic_cost: 0,
            item_model: String::new(),
            item_shader: String::new(),
            item_width: 0,
            item_height: 0,
            description: String::new(),
        },
        weight: 0.0,
        min_rank: 0,
        armor_type: "strike".to_owned(),
        strength: 0,
        slots: 0,
        body: 1.0,
        legs: 0.9,
        hands: 0.8,
        head: 1.5,
        rear_amplify: 2.0,
        mp_to_activate: 0,
        suit: String::new(),
    }
}
