//! M6.5: turning a weapon's damage number into points off a body's HP -- the pipeline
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
//! behave like the original, not to fix it. The implant side itself is not wired yet (M6.8); this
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

use serde::{Deserialize, Serialize};

use super::items::{AmmoInfo, ArmorInfo, DamageType, WeaponInfo};
use super::unit_inv::UnitInv;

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
        // exactly the raw figure only in the body. KDR-80: the CALLER now substitutes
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

/// A body's three resistance columns, already summed with whatever equipment adds (M6.8).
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
/// The unarmoured fallback is the CALLER's duty since KDR-80: a scene passes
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
/// ⭐ Ранения (симптом владельца «фигурка не качается»): код едет в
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::items::ItemCommon;
    use crate::logic::table::Table;

    fn item_common(sys_name: &str) -> ItemCommon {
        ItemCommon {
            sys_name: sys_name.to_owned(),
            name: String::new(),
            basic_cost: 0,
            item_model: String::new(),
            item_shader: String::new(),
            item_width: 0,
            item_height: 0,
            description: String::new(),
        }
    }

    /// Every damage-carrying column of a weapon row, and NOTHING else the shot reads.
    fn weapon_row(
        basic_damage: i32,
        basic_damage_type: DamageType,
        additional_damage: i32,
        additional_damage_type: DamageType,
    ) -> WeaponInfo {
        WeaponInfo {
            common: item_common("test_weapon"),
            weight: 0.0,
            min_rank: 0,
            hold_type: String::new(),
            strength: 0,
            wisdom: 0,
            caliber: 0.0,
            qty_in_aim_shot: 1,
            qty_in_auto_shot: 1,
            mp_to_shot: 0,
            mp_to_reload: 0,
            basic_damage,
            additional_damage,
            basic_damage_type,
            additional_damage_type,
            range: 0,
            basic_quality: 0,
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

    fn ammo_row(
        basic_damage: i32,
        basic_damage_type: DamageType,
        additional_damage: i32,
        additional_damage_type: DamageType,
    ) -> AmmoInfo {
        AmmoInfo {
            common: item_common("test_ammo"),
            caliber: 0.0,
            shells_effect: String::new(),
            basic_damage,
            additional_damage,
            basic_damage_type,
            additional_damage_type,
            range: 0,
            falloff_level: 0,
            damage_falloff: 0,
            basic_quality: 0,
            damage_radius: 0.0,
            trace_effect: String::new(),
            hit_effect: String::new(),
        }
    }

    /// No armour, no distance -- the block runs on the raw table numbers.
    fn block(slots: [DamageSlot; 3], resistances: Resistances) -> BlockOutcome {
        apply_block(slots, None, HitZone::Body, false, 0.0, 0.0, resistances)
    }

    /// The three slots, each from its own pair of columns -- `sub_5BA9C0`. Every number and type is
    /// distinct, so a mutation that swaps two slots or reads the wrong column fails.
    #[test]
    fn a_shot_builds_three_slots_and_only_the_base_one_is_a_sum() {
        let w = weapon_row(6, DamageType::Energy, 10, DamageType::Shock);
        let a = ammo_row(15, DamageType::Strike, 20, DamageType::Flame);
        let slots = shot_slots(&w, Some(&a));

        assert_eq!(
            slots[0],
            DamageSlot {
                amount: 21,
                damage_type: DamageType::Strike
            }
        );
        assert_eq!(
            slots[1],
            DamageSlot {
                amount: 10,
                damage_type: DamageType::Shock
            }
        );
        assert_eq!(
            slots[2],
            DamageSlot {
                amount: 20,
                damage_type: DamageType::Flame
            }
        );
        // The rejected reading, and the one that had this port dealing no damage at all: the base
        // slot's type is the CARTRIDGE's, never the weapon's.
        assert_ne!(slots[0].damage_type, w.basic_damage_type);
    }

    /// A weapon whose own `basic_damage_type` is `none` -- 22 of the 49 shipped rows, `k16` among
    /// them -- still deals its cartridge's damage. This is the exact defect the three slots fixed.
    #[test]
    fn a_weapon_typed_none_still_deals_its_cartridges_damage() {
        let w = weapon_row(0, DamageType::None, 0, DamageType::None);
        let a = ammo_row(15, DamageType::Strike, 0, DamageType::None);
        let slots = shot_slots(&w, Some(&a));
        assert!(!slots[0].is_skipped(), "the base slot must survive");

        let out = block(slots, Resistances::default());
        assert_eq!(out.health_lost, 15);
        assert_eq!(out.total, 15);
        assert_ne!(out.health_lost, 0, "the whole point of the fix");
    }

    /// With no cartridge the base slot keeps the weapon's amount but has no type, so it is skipped.
    #[test]
    fn without_a_cartridge_the_base_slot_has_no_type_and_deals_nothing() {
        let w = weapon_row(30, DamageType::Strike, 0, DamageType::None);
        let slots = shot_slots(&w, None);
        assert_eq!(
            slots[0].amount, 30,
            "the weapon's own number is still there"
        );
        assert_eq!(slots[0].damage_type, DamageType::None);
        assert!(slots[0].is_skipped());
        assert_eq!(block(slots, Resistances::default()).health_lost, 0);
    }

    /// The skip test is `amount != 0 && type != 0`, both halves, and `Unknown` counts as type zero
    /// because the original's parser clamps anything unlisted to `0`.
    #[test]
    fn a_slot_is_skipped_on_a_zero_amount_or_a_zero_type() {
        assert!(DamageSlot {
            amount: 0,
            damage_type: DamageType::Strike
        }
        .is_skipped());
        assert!(DamageSlot {
            amount: 5,
            damage_type: DamageType::None
        }
        .is_skipped());
        assert!(DamageSlot {
            amount: 5,
            damage_type: DamageType::Unknown
        }
        .is_skipped());
        assert!(!DamageSlot {
            amount: 5,
            damage_type: DamageType::Strike
        }
        .is_skipped());
        // Negative amounts are not zero, so they are NOT skipped -- `sub_584750` cannot produce one
        // (it clamps at zero), but the test pins the comparison as `!= 0` rather than `<= 0`.
        assert!(!DamageSlot {
            amount: -5,
            damage_type: DamageType::Strike
        }
        .is_skipped());
    }

    /// The skip test runs AFTER armour and falloff, not on the table number: a slot scaled down to
    /// zero is skipped even though its column says 10.
    #[test]
    fn a_slot_scaled_to_zero_by_range_is_skipped() {
        let slots = [
            DamageSlot {
                amount: 10,
                damage_type: DamageType::Strike,
            },
            DamageSlot {
                amount: 0,
                damage_type: DamageType::None,
            },
            DamageSlot {
                amount: 0,
                damage_type: DamageType::None,
            },
        ];
        // 10 - 200 * 10 / 10 = -190, clamped to 0.
        let out = apply_block(
            slots,
            None,
            HitZone::Body,
            false,
            200.0,
            10.0,
            Resistances::default(),
        );
        assert_eq!(out.slots[0].scaled, 0);
        assert_eq!(out.slots[0].outcome, DamageOutcome::Nothing);
        assert_eq!(out.health_lost, 0);
        assert_eq!(out.total, 0);
    }

    /// Only the physical flavours reach the block total -- `sub_5844B0` returns zero for the other
    /// three even when they do damage. Exhaustive, so a mutation that adds one more flavour fails.
    #[test]
    fn only_strike_energy_and_explosive_reach_the_block_total() {
        for flavour in [
            DamageType::Strike,
            DamageType::Energy,
            DamageType::Explosive,
        ] {
            assert!(contributes_to_total(flavour), "{flavour:?} must count");
        }
        for flavour in [
            DamageType::Shock,
            DamageType::Electric,
            DamageType::Flame,
            DamageType::None,
            DamageType::Unknown,
        ] {
            assert!(!contributes_to_total(flavour), "{flavour:?} must not count");
        }
    }

    /// The asymmetry that is the whole point of `apply_block`: the SAME flame amount is unresisted
    /// in slot 1 and resisted in slot 3, and slot 1's points reach the total while slot 3's do not.
    #[test]
    fn the_base_slot_bypasses_resistance_while_the_additional_slots_do_not() {
        let resistances = Resistances {
            flame: 50,
            ..Default::default()
        };
        let in_base = [
            DamageSlot {
                amount: 100,
                damage_type: DamageType::Flame,
            },
            DamageSlot {
                amount: 0,
                damage_type: DamageType::None,
            },
            DamageSlot {
                amount: 0,
                damage_type: DamageType::None,
            },
        ];
        let base = block(in_base, resistances);
        assert_eq!(base.health_lost, 100, "slot 1 is never resisted");
        assert_eq!(base.total, 100, "slot 1 counts whatever its type");

        let in_third = [
            DamageSlot {
                amount: 0,
                damage_type: DamageType::None,
            },
            DamageSlot {
                amount: 0,
                damage_type: DamageType::None,
            },
            DamageSlot {
                amount: 100,
                damage_type: DamageType::Flame,
            },
        ];
        let third = block(in_third, resistances);
        assert_eq!(third.health_lost, 50, "slot 3 is resisted");
        assert_eq!(third.total, 0, "flame never reaches the total");
        // The rejected symmetric reading: the two slots must NOT agree.
        assert_ne!(base.health_lost, third.health_lost);
        assert_ne!(base.total, third.total);
    }

    /// A whole realistic block: `mag31` with a shock cartridge -- strike base, shock from the
    /// weapon, flame from the ammunition. Every pool is hit differently and the total counts only
    /// the base.
    #[test]
    fn a_three_flavour_block_splits_between_the_pools() {
        let w = weapon_row(6, DamageType::None, 10, DamageType::Shock);
        let a = ammo_row(15, DamageType::Strike, 20, DamageType::Flame);
        let resistances = Resistances {
            shock: 50,
            electric: 0,
            flame: 25,
        };
        let out = block(shot_slots(&w, Some(&a)), resistances);

        // Slot 1: 6 + 15 = 21 strike, straight off the pool.
        assert_eq!(out.slots[0].outcome, DamageOutcome::Health(21));
        assert_eq!(out.slots[0].counted, 21);
        // Slot 2: 10 shock at 50 resistance goes to a pool this port does not model.
        assert_eq!(
            out.slots[1].outcome,
            DamageOutcome::UnmodelledPool {
                damage_type: DamageType::Shock,
                amount: 5
            }
        );
        assert_eq!(out.slots[1].counted, 0);
        // Slot 3: 20 flame at 25 resistance reaches HP.
        assert_eq!(out.slots[2].outcome, DamageOutcome::Health(15));
        assert_eq!(out.slots[2].counted, 0);

        // HP loses the base plus the flame, and nothing of the shock.
        assert_eq!(out.health_lost, 36);
        assert_ne!(out.health_lost, 41, "the shock must not reach HP");
        // The total is the base alone -- so this 36-point hit plays the LIGHT reaction.
        assert_eq!(out.total, 21);
        assert_eq!(hit_reaction(out.total), HitReaction::Light);
    }

    /// Two physical slots DO add up in the total, which is what makes the tear-apart threshold
    /// reachable at all from a single shot.
    #[test]
    fn physical_slots_add_up_in_the_total() {
        let slots = [
            DamageSlot {
                amount: 40,
                damage_type: DamageType::Strike,
            },
            DamageSlot {
                amount: 35,
                damage_type: DamageType::Energy,
            },
            DamageSlot {
                amount: 0,
                damage_type: DamageType::None,
            },
        ];
        let out = block(slots, Resistances::default());
        assert_eq!(out.total, 75);
        assert_eq!(out.health_lost, 75);
        assert_eq!(hit_reaction(out.total), HitReaction::Heavy);
    }

    /// A `type=strike` suit -- the flavour 9 of the 13 shipped rows spell.
    fn armor(body: f32, legs: f32, hands: f32, head: f32, rear_amplify: f32) -> ArmorInfo {
        armor_typed("strike", body, legs, hands, head, rear_amplify)
    }

    fn armor_typed(
        armor_type: &str,
        body: f32,
        legs: f32,
        hands: f32,
        head: f32,
        rear_amplify: f32,
    ) -> ArmorInfo {
        ArmorInfo {
            common: ItemCommon {
                sys_name: "test".to_owned(),
                name: "Test".to_owned(),
                basic_cost: 0,
                item_model: String::new(),
                item_shader: String::new(),
                item_width: 0,
                item_height: 0,
                description: String::new(),
            },
            weight: 0.0,
            min_rank: 0,
            armor_type: armor_type.to_owned(),
            strength: 0,
            slots: 0,
            body,
            legs,
            hands,
            head,
            rear_amplify,
            mp_to_activate: 0,
            suit: "norm".to_owned(),
        }
    }

    /// The four zones read four different columns -- a mutation that collapses two of them onto one
    /// field is caught here.
    #[test]
    fn each_zone_reads_its_own_column() {
        let a = armor(1.0, 0.9, 0.8, 1.5, 2.0);
        assert_eq!(HitZone::Body.multiplier(&a), 1.0);
        assert_eq!(HitZone::Legs.multiplier(&a), 0.9);
        assert_eq!(HitZone::Hands.multiplier(&a), 0.8);
        assert_eq!(HitZone::Head.multiplier(&a), 1.5);
    }

    /// `rear_amplify` multiplies the zone value, and only when the shot came from behind. On a
    /// slot the armour IS for, so the type gate is out of the way.
    #[test]
    fn a_shot_from_behind_multiplies_by_rear_amplify() {
        let a = armor(1.0, 0.9, 0.8, 1.5, 2.0);
        assert_eq!(
            armour_multiplier(&a, HitZone::Body, false, DamageType::Strike),
            1.0
        );
        assert_eq!(
            armour_multiplier(&a, HitZone::Body, true, DamageType::Strike),
            2.0
        );
        assert_eq!(
            armour_multiplier(&a, HitZone::Hands, true, DamageType::Strike),
            1.6
        );
    }

    // ---------------------------------------------------------------------------------------
    // The type gate (`sub_537790`'s first `cmp`) and what `sub_584750` does with its zero.
    // ---------------------------------------------------------------------------------------

    /// The shipped `armors.txt`, read straight off disk -- the same "skip when the corpus is not
    /// mounted" convention `logic/movement.rs`'s species tests use. The point of reading the real
    /// file is that the expected numbers then come from the game's own data rather than from this
    /// module's idea of it.
    fn shipped_armors() -> Option<Table> {
        let base = std::env::var_os("KDR_GAME_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::path::PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster")
            });
        let path = base.join("Data_unpacked/kdr_scripts/Scripts/Logic/armors.txt");
        let bytes = std::fs::read(&path).ok()?;
        Some(Table::parse("armors.txt", &bytes).expect("armors.txt must parse"))
    }

    /// One row of the real table, in this module's own shape. Only the columns the damage step
    /// reads are carried over; everything else is left at the fixture's neutral values.
    fn shipped_row(table: &Table, sys_name: &str) -> ArmorInfo {
        let row = table
            .rows()
            .find(|row| {
                row.required("sys_name")
                    .is_ok_and(|name| name.trim() == sys_name)
            })
            .unwrap_or_else(|| panic!("armors.txt must ship a `{sys_name}` row"));
        let column = |name: &str| {
            row.f32(name)
                .unwrap_or_else(|_| panic!("{sys_name}.{name}"))
        };
        armor_typed(
            row.required("type").expect("type").trim(),
            column("body"),
            column("legs"),
            column("hands"),
            column("head"),
            column("rear_amplify"),
        )
    }

    /// The required real-data case: `nohomoto_sunset` is an `energy` suit, and against a `strike`
    /// slot `sub_537790` returns exactly `0.0` -- not its `body` column, not `1.0`.
    ///
    /// Both sides of the boundary are pinned off the SAME row, so the only difference between the
    /// two assertions is the slot's flavour.
    #[test]
    fn a_shipped_energy_suit_returns_exactly_zero_against_a_strike_slot() {
        let Some(table) = shipped_armors() else {
            eprintln!("skip: KDR game dir unavailable");
            return;
        };
        let sunset = shipped_row(&table, "nohomoto_sunset");
        assert_eq!(sunset.armor_type, "energy", "the row's own type cell");
        assert_eq!(sunset.body, 0.2, "the row's own body column");

        let mismatched = armour_multiplier(&sunset, HitZone::Body, false, DamageType::Strike);
        let matched = armour_multiplier(&sunset, HitZone::Body, false, DamageType::Energy);
        assert_eq!(mismatched, 0.0, "wrong flavour -- `fldz`");
        assert_eq!(matched, 0.2, "right flavour -- the body column");
        // The rejected reading, and the one this port shipped until now: the zone column applies
        // whatever the slot's flavour is.
        assert_ne!(mismatched, matched);
        assert_ne!(mismatched, 0.2);
    }

    /// And the consequence, which is the opposite of what a `0.0` multiplier looks like: the slot
    /// takes FULL damage, because `sub_584750` keeps its `1.0` when the call returns zero.
    #[test]
    fn a_shipped_energy_suit_leaves_a_strike_slot_at_full_damage() {
        let Some(table) = shipped_armors() else {
            eprintln!("skip: KDR game dir unavailable");
            return;
        };
        let sunset = shipped_row(&table, "nohomoto_sunset");

        let through = amount_after_armour_and_range(
            100.0,
            DamageType::Strike,
            Some(&sunset),
            HitZone::Body,
            false,
            0.0,
            0.0,
        );
        assert_eq!(through, 100.0, "wrong-flavour armour scales by 1.0");
        // The two readings this must NOT be: `0.0` (taking the multiplier literally) and `20.0`
        // (applying the column regardless of type).
        assert_ne!(through, 0.0);
        assert_ne!(through, 20.0);

        let energy = amount_after_armour_and_range(
            100.0,
            DamageType::Energy,
            Some(&sunset),
            HitZone::Body,
            false,
            0.0,
            0.0,
        );
        assert_eq!(energy, 20.0, "the flavour it IS for is cut to a fifth");
    }

    /// The practical weight of the finding, measured on the shipped table rather than argued: NO
    /// row spells any of the other four flavours, so a `shock`, `electric`, `explosive` or `flame`
    /// slot meets nothing in the game that reduces it.
    #[test]
    fn no_shipped_row_protects_against_anything_but_strike_or_energy() {
        let Some(table) = shipped_armors() else {
            eprintln!("skip: KDR game dir unavailable");
            return;
        };
        assert_eq!(table.len(), 13, "the shipped row count");

        let mut strike = 0;
        let mut energy = 0;
        for row in table.rows() {
            let sys_name = row
                .required("sys_name")
                .expect("sys_name")
                .trim()
                .to_owned();
            let suit = shipped_row(&table, &sys_name);
            match suit.armor_type.as_str() {
                "strike" => strike += 1,
                "energy" => energy += 1,
                other => panic!("unexpected armour type `{other}` on `{sys_name}`"),
            }
            for flavour in [
                DamageType::Shock,
                DamageType::Electric,
                DamageType::Explosive,
                DamageType::Flame,
            ] {
                for zone in [HitZone::Head, HitZone::Body, HitZone::Hands, HitZone::Legs] {
                    assert_eq!(
                        armour_multiplier(&suit, zone, true, flavour),
                        0.0,
                        "`{sys_name}` must not protect against {flavour:?} on {zone:?}"
                    );
                }
            }
        }
        assert_eq!((strike, energy), (9, 4), "the shipped flavour split");
    }

    /// The gate is checked BEFORE the zone switch and before `rear_amplify`, so a mismatch is zero
    /// on every zone and from either side -- `rear_amplify` cannot revive it.
    #[test]
    fn the_type_gate_runs_ahead_of_the_zone_and_of_rear_amplify() {
        let energy_suit = armor_typed("energy", 0.5, 0.6, 0.7, 0.8, 3.0);
        for zone in [HitZone::Head, HitZone::Body, HitZone::Hands, HitZone::Legs] {
            for from_rear in [false, true] {
                assert_eq!(
                    armour_multiplier(&energy_suit, zone, from_rear, DamageType::Strike),
                    0.0,
                    "{zone:?} from_rear={from_rear}"
                );
            }
        }
        // The same suit on its own flavour still reads its columns and still amplifies from
        // behind, so the zero above is the type gate and not a broken lookup.
        assert_eq!(
            armour_multiplier(&energy_suit, HitZone::Head, true, DamageType::Energy),
            2.4
        );
    }

    /// `sub_584750` guards on the RETURNED PRODUCT, not on the type comparison: an armour row whose
    /// column is literally `0.0` is discarded the same way and lets the whole hit through. No
    /// shipped row can reach this (the smallest number in those columns is `0.2`), but a data
    /// overlay could, and the guard is reproduced rather than reasoned away.
    #[test]
    fn a_zero_column_is_discarded_exactly_like_a_wrong_flavour() {
        let perfect = armor(0.0, 1.0, 1.0, 1.0, 1.0);
        assert_eq!(
            armour_multiplier(&perfect, HitZone::Body, false, DamageType::Strike),
            0.0
        );
        let through = amount_after_armour_and_range(
            100.0,
            DamageType::Strike,
            Some(&perfect),
            HitZone::Body,
            false,
            0.0,
            0.0,
        );
        assert_eq!(through, 100.0, "a 0.0 factor never multiplies");
        assert_ne!(through, 0.0, "the reading that would make the suit perfect");
        // A `rear_amplify` of zero does the same thing to a row that otherwise protects.
        let no_rear = armor(0.5, 0.5, 0.5, 0.5, 0.0);
        assert_eq!(
            armour_multiplier(&no_rear, HitZone::Body, true, DamageType::Strike),
            0.0
        );
        assert_eq!(
            armour_multiplier(&no_rear, HitZone::Body, false, DamageType::Strike),
            0.5
        );
    }

    /// Both loaders fold an unlisted spelling onto `none`'s `0`, so an armour typed with a word the
    /// original's ladder does not list protects against a `none` slot and nothing else.
    #[test]
    fn an_unlisted_armour_spelling_compares_equal_to_none() {
        let odd = armor_typed("plasma", 0.5, 0.5, 0.5, 0.5, 1.0);
        assert_eq!(
            armour_multiplier(&odd, HitZone::Body, false, DamageType::None),
            0.5
        );
        assert_eq!(
            armour_multiplier(&odd, HitZone::Body, false, DamageType::Unknown),
            0.5
        );
        assert_eq!(
            armour_multiplier(&odd, HitZone::Body, false, DamageType::Strike),
            0.0
        );
        // And a `none` suit is the same thing spelled the listed way.
        let none = armor_typed("none", 0.5, 0.5, 0.5, 0.5, 1.0);
        assert_eq!(
            armour_multiplier(&none, HitZone::Body, false, DamageType::Unknown),
            0.5
        );
    }

    /// The whole point, at block level: ONE shot, one suit, three slots of different flavours, and
    /// only the slot the suit is for gets cut. Every number here is exact, and the pre-fix numbers
    /// are pinned as the rejected reading.
    #[test]
    fn a_shipped_energy_suit_cuts_only_the_energy_slot_of_a_three_slot_shot() {
        let Some(table) = shipped_armors() else {
            eprintln!("skip: KDR game dir unavailable");
            return;
        };
        let sunset = shipped_row(&table, "nohomoto_sunset");
        let slots = [
            DamageSlot {
                amount: 100,
                damage_type: DamageType::Energy,
            },
            DamageSlot {
                amount: 50,
                damage_type: DamageType::Strike,
            },
            DamageSlot {
                amount: 30,
                damage_type: DamageType::Flame,
            },
        ];
        let out = apply_block(
            slots,
            Some(&sunset),
            HitZone::Body,
            false,
            0.0,
            0.0,
            Resistances::default(),
        );

        assert_eq!(out.slots[0].scaled, 20, "energy meets the 0.2 body column");
        assert_eq!(
            out.slots[1].scaled, 50,
            "strike passes an energy suit whole"
        );
        assert_eq!(out.slots[2].scaled, 30, "so does flame");
        assert_eq!(out.health_lost, 100);
        assert_eq!(out.total, 70, "energy + strike; flame never counts");
        assert!(tears_the_body_apart(out.total, &shipped()));
        // What the port produced while armour ignored the slot's type: every slot scaled by 0.2.
        assert_ne!(out.health_lost, 36);
        assert_ne!(out.total, 30);
    }

    /// Falloff subtracts a TENTH of `distance * coefficient`, not the whole product.
    #[test]
    fn falloff_divides_the_distance_term_by_ten() {
        assert_eq!(after_falloff(100.0, 20.0, 5.0), 90.0);
        assert_eq!(after_falloff(100.0, 0.0, 5.0), 100.0);
    }

    /// The clamp floor is zero: a shot far enough out does no damage, it does not heal.
    #[test]
    fn a_shot_beyond_its_range_clamps_to_zero_rather_than_going_negative() {
        let out = amount_after_armour_and_range(
            10.0,
            DamageType::Strike,
            None,
            HitZone::Body,
            false,
            1000.0,
            5.0,
        );
        assert_eq!(out, 0.0);
    }

    /// Order check: armour scales the base BEFORE falloff subtracts, so halving the armour changes
    /// the result by less than the full falloff term would suggest if the order were reversed.
    #[test]
    fn armour_scales_before_falloff_subtracts() {
        let half = armor(0.5, 0.5, 0.5, 0.5, 1.0);
        let got = amount_after_armour_and_range(
            100.0,
            DamageType::Strike,
            Some(&half),
            HitZone::Body,
            false,
            20.0,
            5.0,
        );
        // Correct order: 100*0.5 = 50, then 50 - 20*5/10 = 40.
        assert_eq!(got, 40.0);
        // The reversed order would be (100 - 10) * 0.5 = 45, which this must NOT produce.
        assert!((got - 45.0).abs() > 1.0);
    }

    /// Resistance is a percentage, truncated toward zero.
    #[test]
    fn resistance_is_a_percentage_truncated_toward_zero() {
        assert_eq!(resisted(100.0, 0), 100);
        assert_eq!(resisted(100.0, 25), 75);
        assert_eq!(resisted(100.0, 100), 0);
        // 33% off 10 is 6.7, which truncates to 6 rather than rounding to 7.
        assert_eq!(resisted(10.0, 33), 6);
    }

    /// The unclamped case the module doc is about: a resistance past 100 turns damage into healing.
    /// Pinned so a future "surely this should be clamped" edit has to argue with a test.
    #[test]
    fn a_resistance_past_one_hundred_heals_instead_of_hurting() {
        // motty's shipped electric_res of 100 plus electric_implant's +90.
        assert_eq!(resisted(50.0, 190), -45);
    }

    /// Physical flavours never read a resistance at all -- they share the original's single
    /// unresisted branch.
    #[test]
    fn strike_energy_and_explosive_ignore_every_resistance() {
        let all_resistant = Resistances {
            shock: 90,
            electric: 90,
            flame: 90,
        };
        for flavour in [
            DamageType::Strike,
            DamageType::Energy,
            DamageType::Explosive,
        ] {
            assert_eq!(
                route(60.0, flavour, all_resistant),
                DamageOutcome::Health(60),
                "{flavour:?} must be unresisted"
            );
        }
    }

    /// Flame is the only resisted flavour that reaches HP.
    #[test]
    fn flame_reaches_health_but_is_resisted() {
        let r = Resistances {
            flame: 40,
            ..Default::default()
        };
        assert_eq!(
            route(100.0, DamageType::Flame, r),
            DamageOutcome::Health(60)
        );
    }

    /// Shock and electric are reported as unmodelled rather than folded into health -- the port has
    /// no pool for either.
    #[test]
    fn shock_and_electric_are_reported_as_unmodelled_not_applied_to_health() {
        let r = Resistances {
            shock: 50,
            electric: 20,
            flame: 0,
        };
        assert_eq!(
            route(100.0, DamageType::Shock, r),
            DamageOutcome::UnmodelledPool {
                damage_type: DamageType::Shock,
                amount: 50
            }
        );
        assert_eq!(
            route(100.0, DamageType::Electric, r),
            DamageOutcome::UnmodelledPool {
                damage_type: DamageType::Electric,
                amount: 80
            }
        );
    }

    /// `none` and an unlisted spelling do nothing at all.
    #[test]
    fn none_and_unknown_do_nothing() {
        let r = Resistances::default();
        assert_eq!(route(100.0, DamageType::None, r), DamageOutcome::Nothing);
        assert_eq!(route(100.0, DamageType::Unknown, r), DamageOutcome::Nothing);
    }

    /// The shipped constants, matching `unit_inv.rs`'s own value for `explosion_damage_base` (the
    /// file is pinned by the real-data gate in `tests/logic_movepoints.rs`). Only the one field
    /// matters here; the rest are the shipped numbers so nothing reads as arbitrary.
    fn shipped() -> UnitInv {
        UnitInv {
            hex_cost_factor1: 10.0,
            hex_cost_factor2: 1.2,
            hex_cost_factor3: 100.0,
            hex_cost_run_factor: 1.31,
            hex_cost_crouch_factor: 2.0,
            turn_angle_for_1mp: 90.0,
            mps_for_pose_change: 7,
            max_weight_factor: 2.5,
            mps_for_turn_strength_factor: 1.5,
            mps_for_turn_weight_factor: 1.1,
            movepoints_for_use: 3,
            movepoints_for_shipment: 0,
            movepoints_for_landing: 0,
            accuracy_common_factor: 1.0,
            accuracy_unit_factor: 1.2,
            accuracy_ammo_factor: 1.0,
            accuracy_distance_factor: 1.0,
            accuracy_distance_power: 1.1,
            accuracy_weapon_value: 1.01,
            accuracy_weapon_factor: 100.0,
            accuracy_sit_factor: 0.25,
            snapshot_accuracy_factor: 2.0,
            autoshot_accuracy_factor: 2.5,
            accuracy_fall_factor: 1.0,
            accuracy_min_scatter: 0.3,
            accuracy_max_scatter: 0.6,
            grenade_max_bounce: 1,
            grenade_throw_factor1: 7.0,
            grenade_throw_factor2: 0.07,
            grenade_throw_factor3: 10.0,
            grenade_throw_factor4: 10.0,
            grenade_accuracy_factor: 90.0,
            grenade_distance_factor: 3.3,
            explosion_damage_base: 70.0,
            damage_fall_off_factor: 10.0,
            blood: 1.0,
        }
    }

    /// The unshipped second term is zero, so the whole rule is a flat `total >= 70`. Pinned as a
    /// value, because the whole reading of `explosion_damage_base` rests on it.
    #[test]
    fn the_unshipped_factor_is_zero() {
        assert_eq!(EXPLOSION_DAMAGE_FACTOR, 0.0);
    }

    /// The threshold at the shipped constants, on both sides and exactly on it -- the comparison is
    /// `>=`, so 70 itself tears the body apart.
    #[test]
    fn seventy_points_in_one_event_tears_the_body_apart() {
        let inv = shipped();
        assert!(!tears_the_body_apart(69, &inv));
        assert!(tears_the_body_apart(70, &inv));
        assert!(tears_the_body_apart(200, &inv));
        assert!(!tears_the_body_apart(0, &inv));
    }

    /// Damage that HEALS (the over-100 resistance case above) is a negative total, and a negative
    /// total is nowhere near the threshold.
    #[test]
    fn a_healing_event_never_tears_the_body_apart() {
        let inv = shipped();
        assert!(!tears_the_body_apart(-90, &inv));
    }

    /// The general two-term rule, exercised with a factor the shipped data cannot supply: at
    /// `factor = 0.5` the threshold doubles, because `total >= total/2 + base` is `total >= 2*base`.
    #[test]
    fn a_nonzero_factor_moves_the_threshold() {
        assert!(!tears_the_body_apart_with(139, 70.0, 0.5));
        assert!(tears_the_body_apart_with(140, 70.0, 0.5));
        // A factor at or above one makes the rule unsatisfiable for positive damage -- the original
        // has no guard against that either.
        assert!(!tears_the_body_apart_with(1_000_000, 70.0, 1.0));
    }

    /// The reaction split, on both sides of the `cmovg` and exactly on it: 40 is still light.
    #[test]
    fn over_forty_points_plays_the_heavy_reaction() {
        assert_eq!(hit_reaction(1), HitReaction::Light);
        assert_eq!(hit_reaction(40), HitReaction::Light);
        assert_eq!(hit_reaction(41), HitReaction::Heavy);
        assert_eq!(hit_reaction(1000), HitReaction::Heavy);
    }

    /// The codes the original pushes, and the fact that they differ from death's own `3`.
    #[test]
    fn the_reaction_codes_are_the_originals() {
        assert_eq!(HitReaction::Light.code(), 4);
        assert_eq!(HitReaction::Heavy.code(), 7);
        assert_ne!(HitReaction::Light.code(), 3);
        assert_ne!(HitReaction::Heavy.code(), 3);
    }

    /// The bare-body fallback is `armors.txt`'s `base` line, field for field
    /// (`[ДАН]`: strike 1.0/0.9/0.8/1.5, rear 2.0). A port that "simplifies" it to no armour
    /// at all erases the original's bare-head penalty.
    #[test]
    fn the_bare_body_row_is_the_shipped_base_line() {
        let bare = bare_body_armor();
        assert_eq!(bare.armor_type, "strike");
        assert_eq!(
            (bare.body, bare.legs, bare.hands, bare.head),
            (1.0, 0.9, 0.8, 1.5)
        );
        assert_eq!(bare.rear_amplify, 2.0);
    }

    /// The fallback in action: a bare body takes HALF AGAIN a strike in the head, and double
    /// from behind -- the original's `sub_584750` `base` substitution, which is what makes the
    /// owner's «убивает с первого раза в любую броню» headshots real.
    #[test]
    fn a_bare_body_takes_amplified_damage_in_the_head_and_from_behind() {
        let bare = bare_body_armor();
        let empty = || DamageSlot {
            amount: 0,
            damage_type: DamageType::None,
        };
        let slots = [
            DamageSlot {
                amount: 10,
                damage_type: DamageType::Strike,
            },
            empty(),
            empty(),
        ];

        let front = apply_block(
            slots,
            Some(&bare),
            HitZone::Head,
            false,
            0.0,
            0.0,
            Resistances::default(),
        );
        assert_eq!(front.health_lost, 15, "10 * 1.5 in a bare head");
        assert_eq!(front.slots[0].base, 10, "the raw figure stays visible");

        let rear = apply_block(
            slots,
            Some(&bare),
            HitZone::Head,
            true,
            0.0,
            0.0,
            Resistances::default(),
        );
        assert_eq!(rear.health_lost, 30, "10 * 1.5 * 2.0 from behind");
    }
}
