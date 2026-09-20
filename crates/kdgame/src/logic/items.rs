//! The five item tables — `weapons`, `ammunition`, `armors`, `equipment`, `grenades` — as typed
//! records, and the lookup that turns a name from an item script into one of them.
//!
//! This is the data half of the original's `ThingFactory`: what an item IS. Nothing here computes
//! anything (no hit chance, no damage falloff) — that arrives with combat in M6. Column types were
//! measured across every shipped row rather than inferred from a sample: integers are integers on
//! all 182 rows, `basic_accuracy` is always a percentage, and `barrel`/`shell` are always
//! `;`-separated triples.
//!
//! Two conventions the tables use throughout:
//!
//! * `-` means "none". It appears in `description`, `barrel`, `initials` and several model
//!   columns, and is normalised to an empty string / `None` here rather than kept as the literal
//!   text a UI would then have to strip.
//! * Names are `sys_name`s: the same namespace item scripts, spawn tables and container `storage`
//!   properties all draw from.

use serde::{Deserialize, Serialize};

use super::locale2::Locale2;
use super::table::{Row, Table, TableError};
use super::tables::{load_logic_table, LogicError};
use crate::shell::Assets;
use std::collections::BTreeMap;

/// Damage flavour shared by weapons, ammunition and grenades.
///
/// The variants and their [`DamageType::code`]s are the original's own, recovered from the
/// spelling-to-number table `sub_52FB70` (recon note `0x52FB70`, disassembled in full 2026-08-05).
/// Like the `hold_type` and `suit` tables, it is a chain of EXACT string compares — never a prefix
/// match — so a misspelt cell falls through rather than being taken for its nearest neighbour.
///
/// The codes matter because the damage dispatcher `sub_5844B0` switches on them, and the switch is
/// not ordered the way the table is: `strike`/`energy`/`explosive` (1/3/5) reach HP with NO
/// resistance applied, while exactly the three flavours that HAVE a `people.txt` resistance column
/// are the three resisted branches — `shock` (2) against `shock_res`, `electric` (4) against
/// `electric_res`, `flame` (6) against `flame_res`. That the count of resisted codes and the count
/// of resistance columns agree is the cross-check that the recovered numbering is the right one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DamageType {
    #[default]
    None,
    Strike,
    Shock,
    Energy,
    Electric,
    /// Accepted by the original's parser but authored on ZERO shipped rows — measured across
    /// `weapons.txt`, `ammunition.txt` and `grenades.txt`, whose six columns between them spell
    /// only `none` 118, `strike` 77, `energy` 17, `flame` 12, `shock` 11 and `electric` 3 times.
    /// Kept anyway so a data overlay that does author it parses as the original would, instead of
    /// collapsing to [`DamageType::Unknown`].
    Explosive,
    Flame,
    /// A spelling the original's own table does not list either.
    Unknown,
}

impl DamageType {
    #[must_use]
    pub fn parse(value: &str) -> Self {
        match value.trim() {
            "none" | "" | "-" => DamageType::None,
            "strike" => DamageType::Strike,
            "shock" => DamageType::Shock,
            "energy" => DamageType::Energy,
            "electric" => DamageType::Electric,
            "explosive" => DamageType::Explosive,
            "flame" => DamageType::Flame,
            _ => DamageType::Unknown,
        }
    }

    /// The number `sub_52FB70` returns for this spelling — what the damage dispatcher switches on.
    ///
    /// [`DamageType::Unknown`] has no code of its own: the original's table simply never assigns
    /// one, so this returns `None` rather than inventing a sentinel that some future `match` would
    /// then treat as a real flavour.
    #[must_use]
    pub const fn code(self) -> Option<i32> {
        match self {
            DamageType::None => Some(0),
            DamageType::Strike => Some(1),
            DamageType::Shock => Some(2),
            DamageType::Energy => Some(3),
            DamageType::Electric => Some(4),
            DamageType::Explosive => Some(5),
            DamageType::Flame => Some(6),
            DamageType::Unknown => None,
        }
    }
}

/// Columns every item table shares.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ItemCommon {
    pub sys_name: String,
    /// Display name.
    ///
    /// ⚠️ After [`ItemTables::load`] this is the `Scripts/pol/locale2.txt` cell
    /// `<table>.<sys_name>.name`, NOT the table's own `name` column — the column is dead in the
    /// original (see [`crate::logic::locale2`]), and the two disagree on 101 of the 147 shipped
    /// `weapons` display cells. [`ItemCommon::read`] still fills it from the column, so a caller
    /// that parses a table by hand and skips [`ItemTables::localize`] gets the file's own text.
    pub name: String,
    pub basic_cost: i32,
    /// Inventory model/shader and the grid footprint the inventory screen reserves.
    pub item_model: String,
    pub item_shader: String,
    pub item_width: i32,
    pub item_height: i32,
    pub description: String,
}

// `weight` and `min_rank` are NOT common: `ammunition.txt` has neither column. They live on the
// four tables that do carry them, so a reader cannot quietly invent a weight for a round.

impl ItemCommon {
    /// Replace the two display cells with `Scripts/pol/locale2.txt`'s, or with blanks when the
    /// overlay has no key — see [`ItemTables::localize`] for why there is no fallback.
    fn localize(&mut self, locale2: &Locale2, table: &str, sys_name: &str) {
        self.name = locale2.field_owned(table, sys_name, "name");
        self.description = locale2.field_owned(table, sys_name, "description");
    }

    fn read(row: &Row<'_>) -> Result<Self, TableError> {
        Ok(ItemCommon {
            sys_name: text(row, "sys_name")?,
            name: row.required("name")?.trim().to_owned(),
            basic_cost: row.i32("basic_cost")?,
            item_model: text(row, "item_model")?,
            item_shader: text(row, "item_shader")?,
            item_width: row.i32("item_width")?,
            item_height: row.i32("item_height")?,
            description: text(row, "description")?,
        })
    }
}

/// A row of `weapons.txt`.
///
/// ⭐ KDR-147 P9 волна 2: serde — встроенная пушка техники едет в сейве внутри
/// `PopulationPlacement::tech_weapon` (проект `2026-09-20-saves-design.md` §2.3).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct WeaponInfo {
    pub common: ItemCommon,
    pub weight: f32,
    pub min_rank: i32,
    /// `pistol` / `cannon` / `autocannon` … — which animation set and hand slot it uses.
    pub hold_type: String,
    pub strength: i32,
    pub wisdom: i32,
    /// Matches the `caliber` of the ammunition it accepts.
    pub caliber: f32,
    pub qty_in_aim_shot: i32,
    pub qty_in_auto_shot: i32,
    pub mp_to_shot: i32,
    pub mp_to_reload: i32,
    pub basic_damage: i32,
    pub additional_damage: i32,
    pub basic_damage_type: DamageType,
    pub additional_damage_type: DamageType,
    pub range: i32,
    /// **The magazine's capacity in rounds**, despite the column's name — see
    /// [`WeaponInfo::magazine_capacity`], which is the accessor every consumer should use.
    pub basic_quality: i32,
    /// `basic_accuracy` as written: `70%` reads as `70`. Left as the authored percentage rather
    /// than divided, because nothing here knows yet how combat consumes it.
    pub basic_accuracy_percent: i32,
    pub shot_sound: String,
    pub autoshot_sound: String,
    pub ammo_load_sound: String,
    pub hold_model: String,
    pub flash_effect_name: String,
    /// Muzzle offset, from `"x;y;z"`.
    pub barrel: Option<[f32; 3]>,
    /// Shell-ejection offset.
    pub shell: Option<[f32; 3]>,
    pub max_scatter: i32,
}

/// A row of `ammunition.txt`.
#[derive(Debug, Clone, PartialEq)]
pub struct AmmoInfo {
    pub common: ItemCommon,
    pub caliber: f32,
    pub shells_effect: String,
    pub basic_damage: i32,
    pub additional_damage: i32,
    pub basic_damage_type: DamageType,
    pub additional_damage_type: DamageType,
    pub range: i32,
    /// Distance past which damage starts dropping, and by how much.
    pub falloff_level: i32,
    pub damage_falloff: i32,
    /// **The largest count one stack of this cartridge may hold** — see [`AmmoInfo::stack_cap`].
    pub basic_quality: i32,
    pub damage_radius: f32,
    pub trace_effect: String,
    pub hit_effect: String,
}

impl WeaponInfo {
    /// `sub_537F70` — how many rounds this weapon's magazine holds. The reload
    /// ([`super::carried::reload`]) fills up to exactly this, and its enable predicate
    /// (`sub_566AD0`) refuses once the magazine has reached it.
    ///
    /// # Why a column called `basic_quality` is a capacity
    ///
    /// The column name is a red herring and `weapons.txt` has no column that reads as a magazine
    /// size at all, so this was measured rather than guessed. Three independent readings, all of
    /// them of bytes:
    ///
    /// * **The getter.** `0x00537F70: mov eax,[ecx+0x80]; ret` — a plain `int` at `WeaponInfo+0x80`.
    /// * **The parser.** `sub_5401D0` reads each column through a pair of index globals resolved by
    ///   `sub_542F90`. `basic_quality`'s pair is `dword_7042D4`/`dword_7042D8`
    ///   (`00542F90_sub_542F90.c:445`/`:450`), and the store that consumes it is
    ///   `0x005407B7 mov eax,[0x7042D4]` … `0x005407EE lea eax,[ebx+0x80]` /
    ///   `0x005407FB call [0x68195C]` (`operator>>(int&)`). Hex-Rays drops that destination operand,
    ///   as it does for six of the column's neighbours — the seventh time this binary's pseudocode
    ///   has lost information this port needed. The same read, on the same function, lands
    ///   `qty_in_aim_shot` at `+0x7C` and `mp_to_shot` at `+0x90`, which are exactly the two offsets
    ///   [`super::shot::rounds_per_pull`] and [`super::shot::mp_cost`] had already established from
    ///   the tooltip — so the method is cross-checked twice before it is used here.
    /// * **The label the game shows the player.** The tooltip `sub_53AFE0` prints this field under
    ///   the string key `tp_bquality`, and `Scripts/Logic/str_res.txt` spells that key out:
    ///   `tp_bquality<TAB>Количество в обойме:` — literally "amount in the clip".
    ///
    /// A fourth, from the consumer side: `sub_53BCF0` (attach a magazine to a weapon) clamps a
    /// magazine whose count exceeds `*(weaponInfo + 128)` down to it, `128 == 0x80`.
    ///
    /// **Доказано данными**: the shipped column reads as capacities and nothing else would —
    /// `energic`/`mark4` (rocket launchers) `1`, `bumblebee` `3`, `du` `5`, `mark8` (the autocannon)
    /// `100` — and for every caliber it stays at or below that caliber's own
    /// [`AmmoInfo::stack_cap`], which a "quality" score would have no reason to do.
    #[must_use]
    pub const fn magazine_capacity(&self) -> i32 {
        self.basic_quality
    }
}

impl AmmoInfo {
    /// The ceiling `sub_544DC0` clamps any write of a stack's count to — `AmmoInfo+0x78`, the same
    /// `basic_quality` column, read out of `ammunition.txt` this time.
    ///
    /// `sub_544DC0(item, n)` is the original's only count SETTER for an ammunition item
    /// (`sub_51FA60`, the shooting side's, is a different one with a floor at zero):
    /// `v7 = *(*(this+4) + 120); if (v7 >= n) use n else use v7; *(this+6) = that` — i.e.
    /// `count = min(n, info[+0x78])`, `120 == 0x78`. The offset is pinned by the ammunition parser
    /// the same way [`WeaponInfo::magazine_capacity`]'s is: `basic_quality`'s index pair is
    /// `dword_7041EC` (`00540CE0_sub_540CE0.c:292`/`:297`) and the store that consumes it is
    /// `0x0053E1A5 mov eax,[0x7041EC]` … `0x0053E1DC lea eax,[esi+0x78]`. The column just before it,
    /// `caliber` (`dword_7041B4`), lands at `+0x80` — which is exactly where `sub_537850` reads the
    /// float a cartridge is matched to a weapon by, so the mapping is cross-checked here too.
    ///
    /// **Доказано данными: on the shipped tables this clamp never binds.** For every caliber the
    /// cartridges' `basic_quality` is greater than or equal to the largest magazine of that caliber
    /// (`0.4`: ammo 30 vs. weapons 5…15; `1.1`: 100 vs. 20…100; `2.0`: 128 vs. 36…64; `3.1`: 1 vs.
    /// 1 …). It is reproduced anyway because it is proved, it is cheap, and a data overlay that
    /// lowered one row would otherwise diverge silently.
    #[must_use]
    pub const fn stack_cap(&self) -> i32 {
        self.basic_quality
    }
}

/// A row of `armors.txt`.
#[derive(Debug, Clone, PartialEq)]
pub struct ArmorInfo {
    pub common: ItemCommon,
    pub weight: f32,
    pub min_rank: i32,
    /// `strike` / `energy` — what it protects against best.
    pub armor_type: String,
    pub strength: i32,
    /// Implant slots.
    pub slots: i32,
    /// Damage multipliers per hit zone: below 1 protects, above 1 makes it worse.
    pub body: f32,
    pub legs: f32,
    pub hands: f32,
    pub head: f32,
    /// Multiplier applied when hit from behind.
    pub rear_amplify: f32,
    pub mp_to_activate: i32,
    /// `suit` — the visual worn on the character model (`norm`, `suit1`, `scuba`, …).
    pub suit: String,
}

/// A row of `equipment.txt`.
///
/// `Default` — как у `WeaponInfo`: герметичные тестовые фикстуры строят строку руками
/// (см. тесты футпринта/иконки ключа в [`crate::logic::slots`] и [`crate::logic::slot_view`]);
/// боевой путь читает строки таблицы.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EquipmentInfo {
    pub common: ItemCommon,
    pub weight: f32,
    pub min_rank: i32,
    /// `medic` / `scaner` / `camera` / `shield` / `amplifier` / `key` …
    pub equipment_type: String,
    pub hold_type: String,
    /// `None` where the table writes `-`.
    ///
    /// 28 of the 50 rows do — keys, cases, the notebook, the quest crystal — because a key has no
    /// skill requirement, no activation cost and no effect to speak of. `None` says exactly that,
    /// where a `0` would read as "requires skill 0" and could not be told from an authored zero.
    pub wisdom: Option<i32>,
    /// `always` / `on/off` / `one-time` — how it is activated.
    pub status: String,
    pub mp_to_activate: Option<i32>,
    pub basic_effect: Option<i32>,
    pub charge: Option<i32>,
    pub range: Option<i32>,
    pub basic_effect_type: String,
    pub hold_model: String,
    pub effects_visuals: String,
}

/// A row of `grenades.txt`.
#[derive(Debug, Clone, PartialEq)]
pub struct GrenadeInfo {
    pub common: ItemCommon,
    pub weight: f32,
    pub min_rank: i32,
    pub strength: i32,
    pub wisdom: i32,
    pub mp_to_activate: i32,
    pub range: i32,
    pub basic_damage: i32,
    pub additional_damage: i32,
    pub basic_damage_type: DamageType,
    pub additional_damage_type: DamageType,
    pub hold_model: String,
    pub trace_effect: String,
    pub hit_effect: String,
}

/// M11-fix: the `hit_effect` particle name a landed shot plays -- the CARTRIDGE's own when the gun
/// fires one, the gun's own otherwise.
///
/// **Which of the two is authored where is proved by data, not chosen here.** Reading the shipped
/// headers (`head -1 Scripts/Logic/*.txt`):
/// * `weapons.txt` has NO `hit_effect` column at all -- its only effect column is
///   `flash_effect_name`, the muzzle flash. So [`WeaponInfo`] has no such field and a person's shot
///   can only take the name off its cartridge.
/// * `ammunition.txt` has one, and all 51 rows fill it (`hit_small_sparks`, `hit_tiny_explosion`,
///   ... -- counted over the shipped table, zero empty cells). So a shot WITH a cartridge always
///   answers from the cartridge, and the `gun_hit_effect` fallback never fires for a person.
/// * `tech.txt` has one too, and it is the vehicle-gun path: 12 of its 59 rows fill it, the other
///   47 (the unarmed vehicles) leave it empty. A vehicle fires no cartridge
///   (`GameScene::body_weapon` hands `None`), which is exactly when the fallback is taken.
///
/// So the two sources are disjoint on the shipped corpus and the rule cannot be observed to be
/// ambiguous; it is written as a fallback rather than a `match` on "is this a vehicle" so that a
/// modded `ammunition.txt` row with an empty cell degrades to the gun instead of to nothing.
///
/// ⚠️ This only makes the value ARRIVE at the point of impact. Playing the particle is a separate
/// task: the original attaches it to one of four body-point slots (`RealEntity` slot 24,
/// `sub_449A90`), and nothing here does that yet.
#[must_use]
pub fn hit_effect_at_impact<'a>(gun_hit_effect: &'a str, ammo: Option<&'a AmmoInfo>) -> &'a str {
    match ammo {
        Some(ammo) if !ammo.hit_effect.is_empty() => ammo.hit_effect.as_str(),
        _ => gun_hit_effect,
    }
}

/// Which table a name resolves to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    Weapon,
    Ammo,
    Armor,
    Equipment,
    Grenade,
}

/// All five tables, keyed by `sys_name`.
#[derive(Debug, Clone, Default)]
pub struct ItemTables {
    pub weapons: BTreeMap<String, WeaponInfo>,
    pub ammunition: BTreeMap<String, AmmoInfo>,
    pub armors: BTreeMap<String, ArmorInfo>,
    pub equipment: BTreeMap<String, EquipmentInfo>,
    pub grenades: BTreeMap<String, GrenadeInfo>,
}

impl ItemTables {
    /// Read and type all five shipped tables, then replace their display text with
    /// `Scripts/pol/locale2.txt` — see [`Self::localize`], which is where the text the player
    /// actually sees comes from.
    pub fn load(assets: &Assets) -> Result<Self, LogicError> {
        let mut tables = ItemTables {
            weapons: read(&load_logic_table(assets, "weapons")?, read_weapon)?,
            ammunition: read(&load_logic_table(assets, "ammunition")?, read_ammo)?,
            armors: read(&load_logic_table(assets, "armors")?, read_armor)?,
            equipment: read(&load_logic_table(assets, "equipment")?, read_equipment)?,
            grenades: read(&load_logic_table(assets, "grenades")?, read_grenade)?,
        };
        tables.localize(&Locale2::load_or_empty(assets));
        Ok(tables)
    }

    /// Overwrite every `name`/`description` with the `Scripts/pol/locale2.txt` cell for that row.
    ///
    /// ≙ what the original's display sites do (`sub_58A6B0`, `sub_518FB0`, `sub_524CC0` are the
    /// three read in full): they build `<table>.<sys_name>.<column>` and read the overlay, and
    /// they never open the table's own column of that name. The two texts genuinely differ — 101
    /// of the 147 shipped `weapons` display cells disagree between file and overlay — so this is
    /// not a no-op dressed up as fidelity.
    ///
    /// **A missing key blanks the field.** There is no fallback to the table in the original, and
    /// inventing one here would put text on the screen that the game never shows. All 182 item
    /// rows do have both keys (measured), so no shipped item is blanked by this.
    pub fn localize(&mut self, locale2: &Locale2) {
        for (sys_name, row) in &mut self.weapons {
            row.common.localize(locale2, "weapons", sys_name);
        }
        for (sys_name, row) in &mut self.ammunition {
            row.common.localize(locale2, "ammunition", sys_name);
        }
        for (sys_name, row) in &mut self.armors {
            row.common.localize(locale2, "armors", sys_name);
        }
        for (sys_name, row) in &mut self.equipment {
            row.common.localize(locale2, "equipment", sys_name);
        }
        for (sys_name, row) in &mut self.grenades {
            row.common.localize(locale2, "grenades", sys_name);
        }
    }

    /// Which table holds this `sys_name`, if any.
    ///
    /// The namespaces very nearly do not overlap, but `fiery_grenade` is in BOTH
    /// `ammunition.txt` and `grenades.txt` — it is thrown as a grenade and fired as a round — and
    /// this returns the first match in table order (weapon, ammo, armor, equipment, grenade), so
    /// that name reports as `Ammo`.
    ///
    /// Prefer the call that named the item: an item script says `grenade(fiery_grenade)` or
    /// `ammo(fiery_grenade)` and therefore already knows which table to read. This lookup is for
    /// callers that only have a bare name.
    #[must_use]
    pub fn kind_of(&self, sys_name: &str) -> Option<ItemKind> {
        if self.weapons.contains_key(sys_name) {
            Some(ItemKind::Weapon)
        } else if self.ammunition.contains_key(sys_name) {
            Some(ItemKind::Ammo)
        } else if self.armors.contains_key(sys_name) {
            Some(ItemKind::Armor)
        } else if self.equipment.contains_key(sys_name) {
            Some(ItemKind::Equipment)
        } else if self.grenades.contains_key(sys_name) {
            Some(ItemKind::Grenade)
        } else {
            None
        }
    }

    /// The shared columns of whichever record carries this name.
    #[must_use]
    pub fn common(&self, sys_name: &str) -> Option<&ItemCommon> {
        match self.kind_of(sys_name)? {
            ItemKind::Weapon => self.weapons.get(sys_name).map(|item| &item.common),
            ItemKind::Ammo => self.ammunition.get(sys_name).map(|item| &item.common),
            ItemKind::Armor => self.armors.get(sys_name).map(|item| &item.common),
            ItemKind::Equipment => self.equipment.get(sys_name).map(|item| &item.common),
            ItemKind::Grenade => self.grenades.get(sys_name).map(|item| &item.common),
        }
    }

    /// Total record count across the five tables.
    #[must_use]
    pub fn len(&self) -> usize {
        self.weapons.len()
            + self.ammunition.len()
            + self.armors.len()
            + self.equipment.len()
            + self.grenades.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

fn read<T>(
    table: &Table,
    reader: fn(&Row<'_>) -> Result<T, TableError>,
) -> Result<BTreeMap<String, T>, LogicError> {
    let mut records = BTreeMap::new();
    for row in table.rows() {
        let key = row.required("sys_name")?.trim().to_owned();
        records.insert(key, reader(&row)?);
    }
    Ok(records)
}

fn read_weapon(row: &Row<'_>) -> Result<WeaponInfo, TableError> {
    Ok(WeaponInfo {
        common: ItemCommon::read(row)?,
        weight: row.f32("weight")?,
        min_rank: row.i32("min_rank")?,
        hold_type: text(row, "hold_type")?,
        strength: row.i32("strength")?,
        wisdom: row.i32("wisdom")?,
        caliber: row.f32("caliber")?,
        qty_in_aim_shot: row.i32("qty_in_aim_shot")?,
        qty_in_auto_shot: row.i32("qty_in_auto_shot")?,
        mp_to_shot: row.i32("mp_to_shot")?,
        mp_to_reload: row.i32("mp2reload")?,
        basic_damage: row.i32("basic_damage")?,
        additional_damage: row.i32("additional_damage")?,
        basic_damage_type: DamageType::parse(row.required("basic_damage_type")?),
        additional_damage_type: DamageType::parse(row.required("additional_damage_type")?),
        range: row.i32("range")?,
        basic_quality: row.i32("basic_quality")?,
        basic_accuracy_percent: percent(row, "basic_accuracy")?,
        shot_sound: text(row, "shot_sound")?,
        autoshot_sound: text(row, "autoshot_sound")?,
        ammo_load_sound: text(row, "ammo_load_sound")?,
        hold_model: text(row, "hold_model")?,
        flash_effect_name: text(row, "flash_effect_name")?,
        barrel: vector3(row.required("barrel")?),
        shell: vector3(row.required("shell")?),
        max_scatter: row.i32("max_scatter")?,
    })
}

fn read_ammo(row: &Row<'_>) -> Result<AmmoInfo, TableError> {
    Ok(AmmoInfo {
        common: ItemCommon::read(row)?,
        caliber: row.f32("caliber")?,
        shells_effect: text(row, "shells_effect")?,
        basic_damage: row.i32("basic_damage")?,
        additional_damage: row.i32("additional_damage")?,
        basic_damage_type: DamageType::parse(row.required("basic_damage_type")?),
        additional_damage_type: DamageType::parse(row.required("additional_damage_type")?),
        range: row.i32("range")?,
        falloff_level: row.i32("falloff_level")?,
        damage_falloff: row.i32("damage_falloff")?,
        basic_quality: row.i32("basic_quality")?,
        damage_radius: row.f32("damage_radius")?,
        trace_effect: text(row, "trace_effect")?,
        hit_effect: text(row, "hit_effect")?,
    })
}

fn read_armor(row: &Row<'_>) -> Result<ArmorInfo, TableError> {
    Ok(ArmorInfo {
        common: ItemCommon::read(row)?,
        weight: row.f32("weight")?,
        min_rank: row.i32("min_rank")?,
        armor_type: text(row, "type")?,
        strength: row.i32("strength")?,
        slots: row.i32("slots")?,
        body: row.f32("body")?,
        legs: row.f32("legs")?,
        hands: row.f32("hands")?,
        head: row.f32("head")?,
        rear_amplify: row.f32("rear_amplify")?,
        mp_to_activate: row.i32("mp_to_activate")?,
        suit: text(row, "suit")?,
    })
}

fn read_equipment(row: &Row<'_>) -> Result<EquipmentInfo, TableError> {
    Ok(EquipmentInfo {
        common: ItemCommon::read(row)?,
        weight: row.f32("weight")?,
        min_rank: row.i32("min_rank")?,
        equipment_type: text(row, "type")?,
        hold_type: text(row, "hold_type")?,
        wisdom: optional_number(row, "wisdom")?,
        status: text(row, "status")?,
        mp_to_activate: optional_number(row, "mp_to_activate")?,
        basic_effect: optional_number(row, "basic_effect")?,
        charge: optional_number(row, "charge")?,
        range: optional_number(row, "range")?,
        basic_effect_type: text(row, "basic_effect_type")?,
        hold_model: text(row, "hold_model")?,
        effects_visuals: text(row, "effects_visuals")?,
    })
}

fn read_grenade(row: &Row<'_>) -> Result<GrenadeInfo, TableError> {
    Ok(GrenadeInfo {
        common: ItemCommon::read(row)?,
        weight: row.f32("weight")?,
        min_rank: row.i32("min_rank")?,
        strength: row.i32("strength")?,
        wisdom: row.i32("wisdom")?,
        mp_to_activate: row.i32("mp_to_activate")?,
        range: row.i32("range")?,
        basic_damage: row.i32("basic_dmg")?,
        additional_damage: row.i32("additional_dmg")?,
        basic_damage_type: DamageType::parse(row.required("basic_dmg_type")?),
        additional_damage_type: DamageType::parse(row.required("additional_dmg_type")?),
        hold_model: text(row, "hold_model")?,
        trace_effect: text(row, "trace_effect")?,
        hit_effect: text(row, "hit_effect")?,
    })
}

/// A numeric column that may carry the table's `-` "not applicable" marker.
fn optional_number(row: &Row<'_>, column: &str) -> Result<Option<i32>, TableError> {
    let value = row.required(column)?.trim();
    if value.is_empty() || value == "-" {
        return Ok(None);
    }
    row.i32(column).map(Some)
}

/// A text column with the table's `-` "none" convention applied.
fn text(row: &Row<'_>, column: &str) -> Result<String, TableError> {
    let value = row.required(column)?.trim();
    Ok(if value == "-" {
        String::new()
    } else {
        value.to_owned()
    })
}

/// `70%` → `70`.
fn percent(row: &Row<'_>, column: &str) -> Result<i32, TableError> {
    let value = row.required(column)?.trim();
    let digits = value.strip_suffix('%').unwrap_or(value);
    digits.parse().map_err(|_| TableError {
        table: String::new(),
        record: Some(row.number()),
        kind: super::table::TableErrorKind::NotANumber {
            column: column.to_owned(),
            value: value.to_owned(),
        },
    })
}

/// `"0.127;0.017;0.066"` → `[x, y, z]`; a trailing `;` is tolerated because `du`'s barrel has one.
/// `-` and anything unparsable read as `None`.
fn vector3(value: &str) -> Option<[f32; 3]> {
    let value = value.trim().trim_matches('"');
    if value.is_empty() || value == "-" {
        return None;
    }
    let mut parts = value.trim_end_matches(';').split(';');
    let mut vector = [0.0f32; 3];
    for slot in &mut vector {
        *slot = parts.next()?.trim().parse().ok()?;
    }
    parts.next().is_none().then_some(vector)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row_of(header: &str, record: &str) -> Table {
        Table::parse("t.txt", format!("{header}\r\n{record}\r\n").as_bytes()).expect("parse")
    }

    /// Every spelling `sub_52FB70` lists, mapped to the number it returns. Pinned individually
    /// rather than as a loop, so a mutation that swaps two arms is caught by name.
    #[test]
    fn damage_type_codes_match_the_originals_own_table() {
        for (spelling, expected, code) in [
            ("none", DamageType::None, 0),
            ("strike", DamageType::Strike, 1),
            ("shock", DamageType::Shock, 2),
            ("energy", DamageType::Energy, 3),
            ("electric", DamageType::Electric, 4),
            ("explosive", DamageType::Explosive, 5),
            ("flame", DamageType::Flame, 6),
        ] {
            assert_eq!(
                DamageType::parse(spelling),
                expected,
                "parsing {spelling:?}"
            );
            assert_eq!(expected.code(), Some(code), "code of {spelling:?}");
        }
    }

    /// The pairing that makes the numbering credible: exactly the three flavours with a
    /// `people.txt` resistance column are the three the dispatcher (`sub_5844B0`) resists, and they
    /// are the even codes. A future edit that renumbers the table breaks this.
    #[test]
    fn the_resisted_flavours_are_exactly_the_three_with_a_resistance_column() {
        let resisted = [DamageType::Shock, DamageType::Electric, DamageType::Flame];
        for flavour in resisted {
            let code = flavour.code().expect("a listed flavour has a code");
            assert_eq!(code % 2, 0, "{flavour:?} is resisted, so its code is even");
        }
        for flavour in [
            DamageType::Strike,
            DamageType::Energy,
            DamageType::Explosive,
        ] {
            let code = flavour.code().expect("a listed flavour has a code");
            assert_eq!(code % 2, 1, "{flavour:?} is unresisted, so its code is odd");
        }
    }

    /// `-` and an empty cell are the tables' own "none" spellings; anything the original's table
    /// does not list has no code at all, rather than a sentinel a `match` could mistake for a real
    /// flavour.
    #[test]
    fn an_unlisted_spelling_has_no_code() {
        assert_eq!(DamageType::parse("-"), DamageType::None);
        assert_eq!(DamageType::parse(""), DamageType::None);
        assert_eq!(DamageType::parse("plasma"), DamageType::Unknown);
        assert_eq!(DamageType::Unknown.code(), None);
        // Exact compare, never a prefix: the original's table would not take this for `flame`.
        assert_eq!(DamageType::parse("flamethrower"), DamageType::Unknown);
    }

    #[test]
    fn reads_a_weapon_row() {
        let table = row_of(
            "sys_name\tname\tinitials\tbasic_cost\thold_type\tstrength\twisdom\tcaliber\tweight\t\
qty_in_aim_shot\tqty_in_auto_shot\tmp_to_shot\tmp2reload\tbasic_damage\tadditional_damage\t\
basic_damage_type\tadditional_damage_type\trange\tbasic_quality\tbasic_accuracy\tshot_sound\t\
autoshot_sound\tammo_load_sound\thold_model\tflash_effect_name\titem_model\titem_shader\t\
item_width\titem_height\tbarrel\tshell\tdescription\tmin_rank\tmax_scatter",
            "du\tDu\t-\t450\tpistol\t1\t7\t0.4\t0.5\t1\t1\t10\t1\t0\t6\tnone\tshock\t\
0\t5\t60%\tweapons/Du_s\tweapons/Du_s\tweapons/Du_r\tdu\tflash_small_flame\tweapons/du\t\
weapons/du\t4\t3\t\"0.257;0.013;0.083;\"\t\"0.108;0.022;0.081\"\t-\t0\t13",
        );
        let weapon = read_weapon(&table.row(0).expect("row")).expect("weapon");
        assert_eq!(weapon.common.sys_name, "du");
        // Cyrillic decoding is covered by the corpus gate, which reads the real CP1251 bytes;
        // this fixture is a UTF-8 string literal and would be mangled by that same decoder.
        assert_eq!(weapon.common.name, "Du");
        assert_eq!(weapon.common.basic_cost, 450);
        assert_eq!(weapon.basic_accuracy_percent, 60);
        assert_eq!(weapon.additional_damage_type, DamageType::Shock);
        assert_eq!(weapon.basic_damage_type, DamageType::None);
        // Trailing `;` in the shipped value must not lose the triple.
        assert_eq!(weapon.barrel, Some([0.257, 0.013, 0.083]));
        assert_eq!(weapon.shell, Some([0.108, 0.022, 0.081]));
        // `-` reads as absent, not as the literal text.
        assert_eq!(weapon.common.description, "");
    }

    /// M11-fix, audit `docs/audit/m4-characters.md` F6. Two things at once, both off the SHIPPED
    /// `standart_shell` row copied verbatim (header and record) out of `ammunition.txt`:
    ///
    /// 1. `read_ammo` keeps `hit_effect` -- the parser is where the value enters the port at all;
    /// 2. [`hit_effect_at_impact`] prefers the cartridge over the gun, and falls back to the gun
    ///    only when there is no cartridge (a vehicle) or the cartridge's own cell is blank (no
    ///    shipped row is, but a modded one could be).
    ///
    /// The gun string is deliberately DIFFERENT from the cartridge's, so an implementation that
    /// returned the wrong one of the two cannot pass by accident.
    #[test]
    fn a_landed_shot_takes_its_hit_effect_from_the_cartridge_and_falls_back_to_the_gun() {
        let table = row_of(
            "sys_name\tname\tinitials\tcaliber\tshells_effect\tbasic_damage\tadditional_damage\t\
basic_damage_type\tadditional_damage_type\trange\tfalloff_level\tdamage_falloff\tbasic_quality\t\
damage_radius\tfile_name\tshot_name\ttrace_effect\thit_effect\tbasic_cost\titem_model\t\
item_shader\titem_width\titem_height\tdescription",
            "standart_shell\t----------------\t-\t0.4\tshell_0_4\t5\t0\tstrike\tnone\t14\t7\t0\t\
30\t0.1\t\t\ttrace_small_line_orange\thit_small_sparks\t25\tshells_new/standart_shell\t\
ammunition/standart_shell\t2\t2\t-",
        );
        let ammo = read_ammo(&table.row(0).expect("row")).expect("ammo");
        assert_eq!(ammo.hit_effect, "hit_small_sparks");

        // A vehicle gun's own cell, off `tech.txt`'s `cyber_spider_small` row.
        let gun = "hit_shock_explosion";
        assert_eq!(
            hit_effect_at_impact(gun, Some(&ammo)),
            "hit_small_sparks",
            "a cartridge in the gun answers, not the gun"
        );
        assert_eq!(
            hit_effect_at_impact(gun, None),
            "hit_shock_explosion",
            "no cartridge -- the vehicle-gun path"
        );
        let mut blank = ammo.clone();
        blank.hit_effect = String::new();
        assert_eq!(
            hit_effect_at_impact(gun, Some(&blank)),
            "hit_shock_explosion",
            "a blank cartridge cell degrades to the gun, not to nothing"
        );
        assert_eq!(
            hit_effect_at_impact("", Some(&blank)),
            "",
            "neither side authored one: the answer is empty, and the caller shows no particle"
        );
    }

    /// The magazine capacity, off SHIPPED rows copied verbatim (header and record) out of
    /// `weapons.txt` and `ammunition.txt` — `du` and `standart_shell`, the two the tests above
    /// already use, so the fixtures cannot drift from the real columns.
    ///
    /// The expected numbers come from an independent source: the tables themselves, cross-read
    /// against the tooltip label `tp_bquality` = «Количество в обойме» in `str_res.txt`. `du` holds
    /// 5 rounds of a cartridge that stacks 30 to the box — the two are DIFFERENT numbers on purpose,
    /// so an implementation that read the capacity off the cartridge (or the stack cap off the gun)
    /// cannot pass.
    #[test]
    fn the_magazine_capacity_is_the_weapons_basic_quality_and_the_stack_cap_the_cartridges() {
        let weapons = row_of(
            "sys_name\tname\tinitials\tbasic_cost\thold_type\tstrength\twisdom\tcaliber\tweight\t\
qty_in_aim_shot\tqty_in_auto_shot\tmp_to_shot\tmp2reload\tbasic_damage\tadditional_damage\t\
basic_damage_type\tadditional_damage_type\trange\tbasic_quality\tbasic_accuracy\tshot_sound\t\
autoshot_sound\tammo_load_sound\thold_model\tflash_effect_name\titem_model\titem_shader\t\
item_width\titem_height\tbarrel\tshell\tdescription\tmin_rank\tmax_scatter",
            "du\tDu\t-\t450\tpistol\t1\t7\t0.4\t0.5\t1\t1\t10\t1\t0\t6\tnone\tshock\t\
0\t5\t60%\tweapons/Du_s\tweapons/Du_s\tweapons/Du_r\tdu\tflash_small_flame\tweapons/du\t\
weapons/du\t4\t3\t\"0.257;0.013;0.083;\"\t\"0.108;0.022;0.081\"\t-\t0\t13",
        );
        let du = read_weapon(&weapons.row(0).expect("row")).expect("weapon");
        assert_eq!(du.magazine_capacity(), 5);
        assert_eq!(
            du.basic_quality, 5,
            "the accessor reads that column and no other"
        );
        // The neighbouring integer columns of the same row, so a reader that picked up the wrong
        // one of them is caught by value rather than by luck.
        assert_ne!(
            du.magazine_capacity(),
            du.mp_to_reload,
            "mp2reload is 1, not 5"
        );
        assert_ne!(du.magazine_capacity(), du.mp_to_shot, "mp_to_shot is 10");
        assert_ne!(
            du.magazine_capacity(),
            du.qty_in_aim_shot,
            "one round a pull"
        );
        assert_eq!(
            (du.mp_to_reload, du.mp_to_shot, du.qty_in_aim_shot),
            (1, 10, 1)
        );

        let ammunition = row_of(
            "sys_name\tname\tinitials\tcaliber\tshells_effect\tbasic_damage\tadditional_damage\t\
basic_damage_type\tadditional_damage_type\trange\tfalloff_level\tdamage_falloff\tbasic_quality\t\
damage_radius\tfile_name\tshot_name\ttrace_effect\thit_effect\tbasic_cost\titem_model\t\
item_shader\titem_width\titem_height\tdescription",
            "standart_shell\t----------------\t-\t0.4\tshell_0_4\t5\t0\tstrike\tnone\t14\t7\t0\t\
30\t0.1\t\t\ttrace_small_line_orange\thit_small_sparks\t25\tshells_new/standart_shell\t\
ammunition/standart_shell\t2\t2\t-",
        );
        let shell = read_ammo(&ammunition.row(0).expect("row")).expect("ammo");
        assert_eq!(shell.stack_cap(), 30);
        assert_eq!(shell.basic_quality, 30);
        // The pairing the reload depends on: a box holds six magazines' worth, and the cartridge's
        // own ceiling is never the binding one.
        assert!(shell.stack_cap() > du.magazine_capacity());
        // Both rows carry the caliber the compatibility test matches on, and they agree.
        assert_eq!(du.caliber, 0.4);
        assert_eq!(shell.caliber, 0.4);
    }

    #[test]
    fn a_percentage_without_its_sign_still_reads() {
        let table = row_of("sys_name\tbasic_accuracy", "x\t80");
        assert_eq!(
            percent(&table.row(0).expect("row"), "basic_accuracy"),
            Ok(80)
        );
    }

    #[test]
    fn a_dash_vector_reads_as_absent() {
        assert_eq!(vector3("-"), None);
        assert_eq!(vector3(""), None);
        assert_eq!(vector3("1;2"), None);
        assert_eq!(vector3("1;2;3"), Some([1.0, 2.0, 3.0]));
    }

    #[test]
    fn damage_types_cover_the_shipped_spellings() {
        for (text, expected) in [
            ("none", DamageType::None),
            ("strike", DamageType::Strike),
            ("energy", DamageType::Energy),
            ("shock", DamageType::Shock),
            ("electric", DamageType::Electric),
            ("flame", DamageType::Flame),
        ] {
            assert_eq!(DamageType::parse(text), expected);
        }
        assert_eq!(DamageType::parse("plasma"), DamageType::Unknown);
    }

    #[test]
    fn kind_of_reports_which_table_owns_a_name() {
        let mut tables = ItemTables::default();
        tables.grenades.insert(
            "handy_grenade".to_owned(),
            GrenadeInfo {
                common: ItemCommon {
                    sys_name: "handy_grenade".to_owned(),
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
        assert_eq!(tables.kind_of("handy_grenade"), Some(ItemKind::Grenade));
        assert_eq!(tables.kind_of("wolf2"), None);
        assert_eq!(tables.len(), 1);
    }
}
