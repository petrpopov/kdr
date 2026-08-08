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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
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
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ItemCommon {
    pub sys_name: String,
    /// Display name; `-`/`---------` placeholders are kept verbatim, since the UI shows them.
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
#[derive(Debug, Clone, PartialEq, Default)]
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
    pub basic_quality: i32,
    pub damage_radius: f32,
    pub trace_effect: String,
    pub hit_effect: String,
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
#[derive(Debug, Clone, PartialEq)]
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
    /// Read and type all five shipped tables.
    pub fn load(assets: &Assets) -> Result<Self, LogicError> {
        Ok(ItemTables {
            weapons: read(&load_logic_table(assets, "weapons")?, read_weapon)?,
            ammunition: read(&load_logic_table(assets, "ammunition")?, read_ammo)?,
            armors: read(&load_logic_table(assets, "armors")?, read_armor)?,
            equipment: read(&load_logic_table(assets, "equipment")?, read_equipment)?,
            grenades: read(&load_logic_table(assets, "grenades")?, read_grenade)?,
        })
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
