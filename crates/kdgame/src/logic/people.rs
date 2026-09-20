//! `Logic/people.txt` and `Logic/tech.txt` — the catalogue of everyone (and everything mobile)
//! that can exist on a map: stats, skin, animation set, and the bones combat and camera code hang
//! off of.
//!
//! # Measured shapes
//!
//! `people.txt` has **166** data records (36 columns), `tech.txt` **59** (46 columns) — measured
//! directly against the shipped files, matching `tests/logic_tables.rs`'s own
//! `SHIPPED_SHAPES` entries `("people", 36, 166)` and `("tech", 46, 59)`. A task brief that quotes
//! 171/62 is describing an earlier build of the data; this reader and its gate track the shipped
//! corpus, not that number.
//!
//! `people.txt` is who: soldiers, civilians, the player, and a handful of stat-free stand-ins used
//! purely as scriptable props (`speaker`, a health-1 loudspeaker; see the bone-check note below).
//! `tech.txt` is what moves without a skeleton of stats: turrets, drones, cars, buses, gates.
//!
//! # `tech.txt` has no `animations` column because its `skin` column IS the join
//!
//! A `people.txt` row carries two independent references — `animations` (a `species/*.txt` file)
//! and `skin` (a `.SKIN` basename). A `tech.txt` row carries only `skin`, and **that cell is not a
//! filename at all**: it is a key into the `vehicle name` column of `Scripts/species/vehicle.txt`,
//! whose row then supplies BOTH the real `.SKIN` name (its `Skin` column) and the seven action
//! cells.
//!
//! **What proves which cell is the key: the DATA, not the disassembly.** `sub_444980`, the
//! original's `tech.txt`-record loader, opens exactly one file (`unk_70C3D0`, initialized to
//! `"scripts/species/vehicle.txt"` by `sub_67A380`), looks up a string with `sub_4B7560`, walks
//! columns 2..8 through `sub_447200` (seven actions — `Lazy`, `Stay`, `Hurt`, `Walk`, `Turn`,
//! `Shoot`, `Shoot Recoil`), and builds the skin path from column 1 under the
//! `animations/skins/vehicles/` prefix (`unk_70C3C4`), never `characters/`. But the string it
//! looks up is the function's own by-value parameter, and at the call site (`sub_446100`) Hex-Rays
//! prints `sub_444980(this, v17, v18, v19)` with the string built into a different local — so the
//! pseudocode **cannot** tell `sys_name` from the `skin` cell, and an earlier version of this doc
//! claiming it "looks the record's own name up" was overstating what was read. The corpus settles
//! it instead: keyed by `skin`, **59 of 59** `tech.txt` rows hit a `vehicle name` row; keyed by
//! `sys_name`, only **15 of 59** do (the 44 others would find nothing at all, and the 15 that do
//! hit would land on unrelated rows). Only one of the two readings makes the shipped data work.
//!
//! ```text
//! tech.txt[skin] -> species/vehicle.txt["vehicle name"] -> ["Skin"]      -> .SKIN
//!                                                       -> Lazy/Stay/... -> .SKEL
//! ```
//!
//! Measured on the shipped corpus: **all 59 `tech.txt` rows** hit a `vehicle name` key
//! byte-for-byte (no case folding needed) — using **41 distinct** of `vehicle.txt`'s 55 rows, so
//! the remaining 14 rows (`police_car`, `dron`, `sport_fire`, ...) are animation sets nothing
//! shipped ever spawns — and **all 59** of the `Skin` values those rows point at resolve to a
//! shipped file under `Animations/Skins/vehicles/`. The join is exposed as
//! [`PeopleTables::vehicles`]. An earlier reading of this schema treated `tech.skin` as a filename
//! directly; it produced 8 "missing" skins and 3 silently WRONG models (`mini_bus` resolving to
//! `mini_bus.SKIN`, 73 vertices, instead of the `minibus.SKIN` its species row names, 226) — see
//! `docs/bugs/2026-07-31-shipped-data-rot.md` §9, and
//! `tests/level_character.rs::a_placed_tech_body_draws_the_model_its_species_row_names` for the
//! gate that watches the PRODUCTION path rather than re-deriving the join itself.
//!
//! # Why this module exists: the cross-reference checks
//!
//! Every field below that names another asset is checked end-to-end by the corpus gate
//! (`tests/logic_people.rs`), not just parsed:
//!
//! * `animations` (people only) names a `Scripts/species/*.txt` file, read by
//!   [`crate::model::species::Species::parse`].
//! * `skin`/`Suit1..4`/`Scuba` (people) and `skin` (tech) name a `.SKIN` file, read by
//!   [`crate::model::skn2::Skin::parse`].
//! * `shot_bone` (a comma list — [`PersonInfo::shot_bones`]/[`TechInfo::shot_bones`]) and
//!   `view_bone` name bones that must appear among that character's OWN skin's bone names
//!   (`Skin::bone_names`) — the entire reason the three readers in this crate exist together.
//! * `description` (both) was believed to name a key in `str_res.txt`. **That reading did not
//!   survive the 2026-08-10 localization recon** (`docs/audit/m8/recon-localization.md`): the text
//!   a description screen shows comes from `people.<sys_name>.description` in
//!   `Scripts/pol/locale2.txt`, and the consumers read out of the image never open the table's own
//!   column at all. The column is `-` on all 225 shipped rows either way, so nothing measured here
//!   changes; the cross-check against `str_res.txt` in `tests/logic_people.rs` stays as a check
//!   that the cell is unauthored, not as evidence of what the cell means.
//!
//! All four checks compare names **case-insensitively**: the original ships on a case-insensitive
//! filesystem and this port's own asset layer matches that convention
//! (`shell::assets::normalize_logical` lower-cases every index key and every lookup) — the same
//! rule `tests/model_species.rs` already applies to `.SKEL` clip names. A literal-byte comparison
//! here would report shipped files like `MechanicBot_lazy_01.SKEL` as broken references the game
//! plays without trouble.
//!
//! # Data-rot facts worth knowing before writing the gate
//!
//! * **`description` is `-` on every one of the 166 `people.txt` rows** (measured, not just on
//!   `player` as a task brief might suggest) and blank/`-` on all 59 `tech.txt` rows too — the
//!   column is wired to `str_res.txt` but the shipped data never actually uses it. Kept as
//!   `Option<String>` (not normalized to `""`) so a caller cross-checking against `str_res.txt`
//!   still sees "no value was authored" rather than "an empty value was authored".
//! * **Skin-name basenames collide** across the `Characters/` and `items/weapons/` subtrees for
//!   three shipped names — `beyker`, `jack` and `stream` are both a person's own skin AND an
//!   unrelated weapon prop's skin with the identical `sys_name`. All three are real person rows in
//!   `people.txt` referencing themselves (`beyker.skin == "beyker"`, etc.) — a basename-only
//!   resolver picks whichever file it finds first, which is why the gate resolves ambiguous names
//!   by preferring a path under a `Characters/` directory (the same rule a person's *own* skin
//!   always satisfies) rather than an arbitrary tree-walk order.
//! * **The per-character "own skin has this bone" check fails for exactly 7 of 499 `people.txt`
//!   bone references** (3 sys_names — `spacemarine`, `speaker`, `roby_soul` — 1 + 3 + 3 refs), and
//!   for 22 of 106 `tech.txt` references (some because the row's `skin` itself does not exist at
//!   all — see below). **Every one of those 29 failures is still a real bone name found SOMEWHERE
//!   in the shipped `.SKIN` corpus** — none is a typo — so the reference is not a phantom, only a
//!   per-model naming mismatch: `space_marine.SKIN` names its torso bone `Bip01 Spine3`, not the
//!   `Bip01 Spine2` `spacemarine`'s row asks for, and `speaker.SKIN` is a 2-bone stub prop mesh (a
//!   loudspeaker, `health = 1`, never fires) that was never given the humanoid `Bip01 Spine2`/
//!   `Bip01 Head` bones its row's `shot_bone`/`view_bone` name. Reproduced, not "fixed" — see
//!   `docs/bugs/2026-07-31-shipped-data-rot.md`.
//! * **8 distinct `tech.txt` skin names do not exist as any shipped `.SKIN` file, under any
//!   casing** — `city_car_1`..`city_car_4`, `city_bus_2`, `gate`, `spaceship`, `walking_death`
//!   (16 of the 59 rows reference one of these). The asymmetry is exact: `city_bus_01`'s rows
//!   resolve to the shipped `bus2.SKIN`, but every `city_bus_02*` row asks for `city_bus_2`, which
//!   was never shipped.
//!
//! # `tech.txt`'s combined damage cells
//!
//! Unlike `weapons.txt`/`ammunition.txt`/`grenades.txt` (`logic/items.rs`), which split an amount
//! and its [`DamageType`] into two separate columns, `tech.txt` packs both into ONE cell —
//! `"80,strike"` — for `basic_damage`, `additional_damage` and `death_damage`. `basic_damage` and
//! `additional_damage` also use the bare literal `none` (no comma at all) when a row has no
//! secondary damage; `death_damage` never does (measured: 0 of 59 rows). [`TechDamage::parse`]
//! handles both shapes.
//!
//! # `sight_radius`/`sight_angle` stay `i32` here — the unit conversion is the CALLER's job
//!
//! Both columns (`people.txt` 12/13 of 36, `tech.txt` 29/30 of 46) parse as plain [`i32`] — every
//! one of the 166 `people.txt` and 59 `tech.txt` rows carries an exact integer cell (measured
//! directly against the shipped files: no fractional `sight_radius`/`sight_angle` value exists
//! anywhere in the corpus), so there is nothing this reader gains from widening either field to
//! `f32`. **Neither value is usable AS the stored integer at runtime, though**: `sight_angle` is
//! the FULL cone width in DEGREES (`sub_5193A0`, `crate::logic::vision`'s own module doc) — a
//! caller must convert it to `cos(sight_angle.to_radians() * 0.5)` before comparing against
//! anything, not consume it as a half-angle or as a raw cosine — and `sight_radius` is a world-unit
//! distance that happens to equal a hex count only because every shipped `.grid`'s hex pitch is
//! `1.0` (`logic::hex`'s own module doc). [`crate::logic::vision::Spectator::new`] is the one place
//! in this crate that performs that conversion; nothing here does it, so a future caller reading
//! either field directly (bypassing `Spectator`) must not skip it.

use serde::{Deserialize, Serialize};

use super::items::DamageType;
use super::items::{ItemCommon, WeaponInfo};
use super::locale2::Locale2;
use super::table::{Row, Table, TableError, TableErrorKind};
use super::tables::{load_logic_table, LogicError};
use super::trade::TraderTable;
use crate::model::species::VehicleAnim;
use crate::shell::Assets;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// The `Scripts/species/` file that carries the vehicle/robot shape (one row per vehicle, columns
/// are actions directly — `crate::model::species`'s module doc). **Exactly one file, because the
/// original opens exactly one**: `sub_444980` (`0x444980`, the `tech.txt`-record loader) resolves a
/// single path global, `unk_70C3D0`, which `sub_67A380` (`0x67A380`) initializes with the literal
/// `"scripts/species/vehicle.txt"` — there is no second `open` anywhere in it.
///
/// **M4-review correction.** This used to be a two-element list that also loaded
/// `datavz/Scripts/species/small_rat.txt` (1 row, `vehicle name = small_rat`), described as "56
/// rows, exactly the set of keys `tech.txt`'s `skin` column indexes into". Both halves were wrong,
/// measured on the shipped corpus: the 59 `tech.txt` rows name only **41 distinct** keys out of
/// `vehicle.txt`'s own 55 (14 vehicle rows are referenced by nothing), and **no row references
/// `small_rat` at all** — so the extra file added a row the loader could never reach while making
/// the port read a file the original does not. Dropping it changes nothing downstream and one
/// number: [`PeopleTables::vehicles`] holds 55 entries, not 56. Note the file itself is not
/// unused data — `crate::model::species`'s corpus gate still parses all 37 shipped
/// `species/*.txt`, this one included; it is only the `tech.txt` JOIN that never looks at it.
pub const VEHICLE_SPECIES_FILES: [&str; 1] = ["Scripts/species/vehicle.txt"];

/// `people.txt`'s `type` column. Measured across all 166 rows: exactly these four spellings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PersonRole {
    Hero,
    Antihero,
    Civilian,
    Enemy,
    /// A spelling not in the shipped corpus, kept rather than erroring so a modded row still
    /// reads — mirrors [`DamageType::Unknown`]'s reasoning.
    Unknown,
}

impl PersonRole {
    #[must_use]
    pub fn parse(value: &str) -> Self {
        match value.trim() {
            "hero" => PersonRole::Hero,
            "antihero" => PersonRole::Antihero,
            "civilian" => PersonRole::Civilian,
            "enemy" => PersonRole::Enemy,
            _ => PersonRole::Unknown,
        }
    }
}

/// One row of `people.txt`.
#[derive(Debug, Clone, PartialEq)]
pub struct PersonInfo {
    pub sys_name: String,
    /// Display name. ⚠️ After [`PeopleTables::load`] this is `people.<sys_name>.name` from
    /// `Scripts/pol/locale2.txt`, not the table's own column — see [`PeopleTables::localize`].
    pub name: String,
    pub role: PersonRole,
    pub health: i32,
    pub strength: i32,
    pub dexterity: i32,
    pub reaction: i32,
    pub accuracy: i32,
    pub morale: i32,
    pub wisdom: i32,
    pub mechanics: i32,
    pub sight_radius: i32,
    pub sight_angle: i32,
    pub experience: i32,
    pub flame_res: i32,
    pub electric_res: i32,
    pub shock_res: i32,
    pub base_levelup: i32,
    pub levelup_rise: i32,
    pub fibre: f32,
    /// Faction name (`army`, `player`, `syndicate`, ...) — 10 distinct values shipped, kept as
    /// plain text since nothing in this module interprets faction relationships.
    pub force: String,
    /// `str_res.txt` key. `-` on every one of the 166 shipped rows (measured) — see the module
    /// doc. Kept as `Option<String>` rather than normalized to `""`, so a caller cross-checking
    /// against `str_res.txt` can tell "nothing was authored" from "an empty value was authored".
    pub description: Option<String>,
    /// `Scripts/species/*.txt` reference (e.g. `scripts/species/armyuser.txt`), read by
    /// [`crate::model::species::Species::parse`]. Never blank on the shipped corpus.
    pub animations: String,
    pub skin: String,
    /// `Suit1`..`Suit4`, in that order.
    pub suits: [String; 4],
    /// `-`/blank on 2 of 166 rows (`tony`, `oilrill` — both heroes with no scuba outfit).
    pub scuba: Option<String>,
    pub danger_points: i32,
    /// `shot_bone` is a comma list on every shipped row — usually 2 entries
    /// (`Bip01 Spine2,Bip01 Head`, 164 of 166 rows) but `rg` (a droid) lists 3
    /// (`Bone06,Bone07,Bone09`); split here rather than kept as one string. Note this is a
    /// COMMA-only list and deliberately NOT the clip-cell tokenizer
    /// (`crate::model::species`'s `CLIP_CELL_DELIMITERS`, which also cuts on space/dot/semicolon/
    /// tab): a bone name contains a space in almost every shipped row, so cutting on space here
    /// would split `Bip01 Spine2` into two bones that no skin has. Different column, different
    /// loader, different rule.
    pub shot_bones: Vec<String>,
    /// Never blank on the shipped corpus (unlike `tech.txt`'s, see [`TechInfo::view_bone`]).
    pub view_bone: String,
    pub rank: i32,
    pub cannot_dismiss: bool,
    pub can_swap: bool,
    pub can_use_scuba: bool,
}

/// `tech.txt`'s `size` column. Measured: exactly these four spellings across all 59 rows.
///
/// # It decides how many CELLS the vehicle stands on — and the numbering is not ordinal
///
/// `sub_513780` is the engine's own parser for this column, and it maps the four words to codes in
/// this order: **`tiny` → 0, `huge` → 1, `small` → 2, `large` → 3** (anything else throws
/// `CasusImprovisus` — the shipped corpus never exercises that). `sub_55B580`, which stamps the
/// occupant into the cell table, then reads that code as
/// `if (code != 0) { first ring; if (code != 2) { second ring } }` — so `huge` and `large`, whose
/// codes bracket `small`'s, both get BOTH rings while `small` gets one. Lining `tiny/small/large/
/// huge` up against `0/1/2/3` in the obvious order would give three of the four rows the wrong
/// footprint; [`TechSize::occupied_rings`] goes through the codes for exactly that reason.
///
/// A `people.txt` body has no size column and needs none: the human branch of the same visitor
/// (`sub_55D1E0`) never writes the size field at all, so its sentinel survives and `sub_55B580` is
/// never called — **a person always occupies exactly one cell**. Recon note `0x55D210`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TechSize {
    Tiny,
    Small,
    Large,
    Huge,
    /// A spelling not in the shipped corpus.
    #[default]
    Unknown,
}

impl TechSize {
    #[must_use]
    pub fn parse(value: &str) -> Self {
        match value.trim() {
            "tiny" => TechSize::Tiny,
            "small" => TechSize::Small,
            "large" => TechSize::Large,
            "huge" => TechSize::Huge,
            _ => TechSize::Unknown,
        }
    }

    /// `sub_513780`'s own code for this word — the number the entity hands the cell-occupancy
    /// visitor, not an ordering of sizes. `None` for [`TechSize::Unknown`], which the engine
    /// cannot produce at all (it throws instead of returning a code).
    #[must_use]
    pub fn code(self) -> Option<i32> {
        match self {
            TechSize::Tiny => Some(0),
            TechSize::Huge => Some(1),
            TechSize::Small => Some(2),
            TechSize::Large => Some(3),
            TechSize::Unknown => None,
        }
    }

    /// How many rings of cells around its own centre a vehicle of this size occupies —
    /// `sub_55B580`'s two nested tests applied to [`TechSize::code`], so **1 / 7 / 19** cells for
    /// `tiny` / `small` / `huge`-and-`large` (feed it to [`crate::logic::hex::footprint`]).
    ///
    /// [`TechSize::Unknown`] answers `0`. The engine has no such case — an unparsable `size` word
    /// aborts the whole row — so this is the port choosing the least invasive answer for data the
    /// original would have refused, not a recovered rule.
    #[must_use]
    pub fn occupied_rings(self) -> usize {
        match self.code() {
            Some(0) | None => 0,
            Some(2) => 1,
            Some(_) => 2,
        }
    }
}

/// `tech.txt`'s `type` column. Measured: exactly these two spellings across all 59 rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TechKind {
    Robot,
    Tech,
    /// A spelling not in the shipped corpus.
    #[default]
    Unknown,
}

impl TechKind {
    #[must_use]
    pub fn parse(value: &str) -> Self {
        match value.trim() {
            "robot" => TechKind::Robot,
            "tech" => TechKind::Tech,
            _ => TechKind::Unknown,
        }
    }
}

/// One of `tech.txt`'s combined `"amount,type"` damage cells — see the module doc for why this
/// differs from `logic/items.rs`'s two-column convention.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct TechDamage {
    pub amount: i32,
    pub damage_type: DamageType,
}

impl TechDamage {
    /// Parses either shape the corpus uses: the bare literal `none` (no comma, `amount = 0`,
    /// `damage_type = None`; used by `basic_damage`/`additional_damage`, never by `death_damage`),
    /// or `"<amount>,<type>"`.
    fn parse(row: &Row<'_>, column: &'static str) -> Result<Self, TableError> {
        let raw = row.required(column)?.trim();
        if raw.eq_ignore_ascii_case("none") {
            return Ok(TechDamage {
                amount: 0,
                damage_type: DamageType::None,
            });
        }
        let Some((amount_text, type_text)) = raw.split_once(',') else {
            return Err(malformed(row, column, raw));
        };
        let amount = amount_text
            .trim()
            .parse()
            .map_err(|_| malformed(row, column, raw))?;
        Ok(TechDamage {
            amount,
            damage_type: DamageType::parse(type_text),
        })
    }
}

/// One row of `tech.txt`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TechInfo {
    pub sys_name: String,
    /// Display name. ⚠️ After [`PeopleTables::load`] this is `tech.<sys_name>.name` from
    /// `Scripts/pol/locale2.txt`, not the table's own column — see [`PeopleTables::localize`].
    pub name: String,
    pub size: TechSize,
    pub kind: TechKind,
    pub movepoints: i32,
    pub basic_damage: TechDamage,
    pub additional_damage: TechDamage,
    pub death_damage: TechDamage,
    pub death_radius: f32,
    pub death_effect: String,
    pub range: f32,
    pub radius: f32,
    pub accuracy: i32,
    pub shots: i32,
    pub quality: i32,
    pub mp_shot: i32,
    pub shells_effect: String,
    pub fall_off: i32,
    pub weapon_icon: String,
    /// Ammunition caption shown beside the vehicle's weapon. ⚠️ After [`PeopleTables::load`] this
    /// is `tech.<sys_name>.ammo_info` from `Scripts/pol/locale2.txt` (55 shipped keys), not the
    /// table's own column — see [`PeopleTables::localize`].
    pub ammo_info: String,
    pub skin: String,
    pub flash_effect: String,
    pub trace_effect: String,
    pub hit_effect: String,
    /// `"x;y;z"` offset text, kept unparsed — same convention as
    /// [`crate::model::species::VehicleAnim::barrel_one`], out of this module's scope.
    pub shell: String,
    pub capacity: i32,
    pub dexterity: i32,
    pub reaction: i32,
    pub sight_radius: i32,
    pub sight_angle: i32,
    pub drive: i32,
    pub intelligence: i32,
    /// Which damage flavour it resists best (`strike`/`energy`/`none` on the shipped corpus) —
    /// the same [`DamageType`] `weapons.txt` uses, not a `tech.txt`-specific spelling.
    pub armor: DamageType,
    pub health: i32,
    pub experience_for_kill: i32,
    pub experience_for_hack: i32,
    pub shot_sound: String,
    pub move_sound: String,
    pub lazy_sound: String,
    pub damage_sound: String,
    pub explode_sound: String,
    pub engine_sound: String,
    /// `str_res.txt` key. Blank or `-` on every one of the 59 shipped rows (measured) — see the
    /// module doc.
    pub description: Option<String>,
    pub danger_points: i32,
    /// Comma list, same convention as [`PersonInfo::shot_bones`]. Blank on 3 of 59 rows (the three
    /// `gate_*` entries — a gate has nothing to aim from).
    pub shot_bones: Vec<String>,
    /// Blank on 24 of 59 rows (mostly vehicles that are driven, not aimed through a bone).
    pub view_bone: Option<String>,
}

impl TechInfo {
    /// M9: whether this vehicle has a weapon at all.
    ///
    /// A vehicle carries no inventory -- its gun IS its `tech.txt` row (`basic_damage`,
    /// `additional_damage`, `range`, `accuracy`, `shots`, `mp_shot`). Asking
    /// [`super::carried::weapon_in_hands_with_ammo`] for a weapon in its hands, which is what this
    /// port did before M9, answers "unarmed" for every vehicle ever built and strands it in a
    /// weapon hunt its own node class cannot even express.
    ///
    /// The shipped corpus makes the distinction real rather than academic: `patrol_drone` has
    /// `basic_damage = none` but `additional_damage = 41,shock` at range `5.5`; `cyber_spider` has
    /// `12,strike` at range `26`; and `armored_vechicle` has zeroes across every one of those
    /// columns, so it is genuinely unarmed -- which fits its `fixedtech` row, a vehicle meant to
    /// sit where it is put. Testing the damage columns alone would call the drone armed and the
    /// hulk armed too on a row with range but no gun; testing `range` alone would disarm the
    /// drone, whose damage is entirely in the ADDITIONAL column. Both tests are needed.
    #[must_use]
    pub fn is_armed(&self) -> bool {
        self.range > 0.0 && (self.basic_damage.amount > 0 || self.additional_damage.amount > 0)
    }

    /// M9.7: this vehicle's built-in gun, as the `weapons.txt` row the shot pipeline expects.
    ///
    /// **The engine really does treat the two as interchangeable at the point of use.** A body's
    /// combat numbers are read through TWO vtable slots, not one: slot 5 (`vtable + 20`) is the
    /// human side and yields the item in the hands, slot 7 (`vtable + 28`) is the vehicle side --
    /// and where both exist the vehicle's answer OVERWRITES the human one. Read off
    /// `FixedHexComparator` (`sub_5B3880`), whose weapon-range block is exactly:
    ///
    /// ```text
    /// v7 = (*(vtable + 20))(entity);            // the person's side
    /// if (v7) { item = sub_516A10(v7, 5);       // slot 5 = hands
    ///           if (sub_4FB390(item) == 1) v4 = sum of two sub_537FB0;   // an ordinary weapon
    ///           if (sub_4FB390(item) == 4) v4 = (int)sub_527CC0(...); }  // type 4
    /// v20 = (*(vtable + 28))(entity);           // the VEHICLE side
    /// if (v20) v4 = sub_516690(sub_5B23E0(v20));   // unconditional overwrite
    /// ```
    ///
    /// So a vehicle is not "a body holding a weapon" in the original either -- its numbers come
    /// from its own record. This port has one shot pipeline
    /// ([`super::attack::resolve_shot`]), so the faithful way to feed it is to present the
    /// `tech.txt` row in the shape it already reads.
    ///
    /// The mapping is column-for-column, because `tech.txt` duplicates the `weapons.txt` schema
    /// for exactly this purpose: `mp_shot` -> `mp_to_shot`, `range` -> `range`, `accuracy` ->
    /// `basic_accuracy_percent`, `quality` -> `basic_quality`, and both damage pairs straight
    /// across.
    ///
    /// ⚠️ What is NOT mapped, and is left at its zero rather than invented: `qty_in_auto_shot`
    /// (`tech.txt`'s `shots` is a magazine size, not a burst length -- every shipped row says `50`
    /// or `0`, which no burst is), `max_scatter`, `caliber` and the model columns. A vehicle
    /// therefore fires single shots only. `fall_off` IS a `tech.txt` column but this port's
    /// accuracy falloff is supplied by the caller (`accuracy::ShotInputs::falloff`, whose source is
    /// unresolved), so it stays out of here too.
    #[must_use]
    pub fn as_weapon(&self) -> WeaponInfo {
        WeaponInfo {
            common: ItemCommon {
                sys_name: self.sys_name.clone(),
                name: self.name.clone(),
                ..ItemCommon::default()
            },
            mp_to_shot: self.mp_shot,
            basic_damage: self.basic_damage.amount,
            basic_damage_type: self.basic_damage.damage_type,
            additional_damage: self.additional_damage.amount,
            additional_damage_type: self.additional_damage.damage_type,
            // `weapons.txt` keeps range as an integer; `tech.txt` authors it with a decimal
            // (`5.5` for a drone), so this truncates -- the same direction the original's own
            // `(int)sub_527CC0(...)` cast goes in the branch quoted above.
            range: self.range as i32,
            basic_accuracy_percent: self.accuracy,
            basic_quality: self.quality,
            // One shot per trigger pull: see the warning above on why `shots` is not a burst.
            qty_in_aim_shot: 1,
            // `tech.txt` carries its own `shot_sound` column, in the same spelling
            // `weapons.txt` uses (`technics/drone_shot`), so the shot site can name a vehicle's
            // sound off shipped data instead of falling silent. There is deliberately NO
            // `autoshot_sound` here: `tech.txt` has no such column, and a vehicle fires single
            // shots anyway (see above). The three remaining sound columns (`move_sound`,
            // `lazy_sound`, `engine_sound`, `damage_sound`, `explode_sound`) belong to events this
            // port has no site for and stay on `TechInfo` rather than being smuggled in here.
            shot_sound: self.shot_sound.clone(),
            ..WeaponInfo::default()
        }
    }
}

/// Both tables, read and typed together, plus the vehicle animation sets `tech.txt` indexes into.
#[derive(Debug, Clone, Default)]
pub struct PeopleTables {
    pub people: BTreeMap<String, PersonInfo>,
    pub tech: BTreeMap<String, TechInfo>,
    /// `Scripts/species/vehicle.txt`'s 55 rows, keyed by their `vehicle name` column —
    /// the key [`TechInfo::skin`] holds. Kept here rather than resolved lazily by the renderer
    /// because the original does the same join in its `tech.txt`-record loader (`sub_444980`,
    /// which opens `scripts/species/vehicle.txt` itself), and because nothing downstream can use
    /// a `TechInfo` for drawing without it.
    ///
    /// Keys are stored EXACTLY as shipped (`Gorn5`, not `gorn5`): all 59 `tech.txt` rows hit a
    /// key byte-for-byte, so no case folding is needed to reproduce the original's
    /// `sub_4B7560` string lookup. `crate::model::species::VehicleAnim::name` holds the same
    /// text.
    pub vehicles: BTreeMap<String, VehicleAnim>,
    /// `Scripts/Logic/traders.txt`'s 15 columns — the THIRD catalogue a `Scripts/Spawn/<level>.txt`
    /// row can name a body out of ([`crate::logic::spawn::Section::Traders`]), sitting here for the
    /// same reason [`Self::vehicles`] does: the body cannot be seated without it.
    ///
    /// The original reads it from the trader spawner (`TraderXlsSpawner`, `sub_54D270`, which calls
    /// `TraderThingFactory` on the column), so this is not a port-side rearrangement of the data —
    /// it is where a placed trader's own definition lives.
    pub traders: TraderTable,
}

impl PeopleTables {
    /// Reads and types every shipped row of `people.txt`, `tech.txt`, `traders.txt` and the two
    /// vehicle `Scripts/species/` files ([`VEHICLE_SPECIES_FILES`]).
    pub fn load(assets: &Assets) -> Result<Self, LogicError> {
        let mut tables = PeopleTables {
            people: read(&load_logic_table(assets, "people")?, read_person)?,
            tech: read(&load_logic_table(assets, "tech")?, read_tech)?,
            vehicles: read_vehicles(assets)?,
            traders: TraderTable::load(assets)?,
        };
        tables.localize(&Locale2::load_or_empty(assets));
        Ok(tables)
    }

    /// Replace every displayed name with its `Scripts/pol/locale2.txt` cell.
    ///
    /// Same finding as [`super::items::ItemTables::localize`]: the original's display sites read
    /// `people.<sys_name>.name` / `tech.<sys_name>.name` out of the overlay and never touch the
    /// `name` column of the table, and the two disagree on 210 of the 316 shipped `people` cells.
    ///
    /// **A missing key blanks the name**, because the original has no fallback. Four shipped rows
    /// land there — `people.speaker`, `people.tom_1` and two `tech.txt` rows — and the original
    /// really does show them blank; `speaker`'s own column reads `Оралка----------`, which is
    /// placeholder text nobody was ever meant to see.
    ///
    /// `description` is deliberately NOT touched: on this port it is an `Option<String>` holding
    /// the table's raw cell (`-` on all 166 + 59 shipped rows) and is typed as a key, not as
    /// display text. The overlay's `people.<x>.description` is the text a description SCREEN would
    /// show, and the port has no such screen — [`Locale2::field`] serves it directly when one
    /// arrives, rather than this reader changing what the field means.
    pub fn localize(&mut self, locale2: &Locale2) {
        for (sys_name, person) in &mut self.people {
            person.name = locale2.field_owned("people", sys_name, "name");
        }
        for (sys_name, tech) in &mut self.tech {
            tech.name = locale2.field_owned("tech", sys_name, "name");
            tech.ammo_info = locale2.field_owned("tech", sys_name, "ammo_info");
        }
    }

    /// The `species/vehicle.txt` row that supplies `tech`'s real `.SKIN` name and its seven action
    /// cells — the join `sub_444980` performs, keyed by [`TechInfo::skin`] (a `vehicle name`, not a
    /// filename; see the module doc). Compose with
    /// [`crate::model::skin_mesh::vehicle_skin_logical_path`] to get the model a `tech.txt` row
    /// actually draws as; going through [`TechInfo::skin`] instead silently picks a DIFFERENT
    /// shipped file for `mini_bus`, `armored_vechicle` and `armored_vechicle_2`.
    ///
    /// `None` would mean a `tech.txt` row naming a `vehicle name` that neither species file has;
    /// no shipped row does (59/59 resolve, measured by `tests/logic_people.rs`).
    #[must_use]
    pub fn vehicle_of(&self, tech: &TechInfo) -> Option<&VehicleAnim> {
        self.vehicles.get(&tech.skin)
    }

    /// `people.txt` + `tech.txt` records. Deliberately NOT counting [`Self::vehicles`]: this is the
    /// pair of catalogues the two tables define, and `tests/logic_people.rs` pins it at 166 + 59.
    #[must_use]
    pub fn len(&self) -> usize {
        self.people.len() + self.tech.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Reads [`VEHICLE_SPECIES_FILES`] into one `vehicle name` → row map (55 rows, 55 distinct names
/// — measured; a duplicate name would keep the later row, as `BTreeMap::insert` does). Written as
/// a loop over a list rather than a single read so that adding a file back is a one-line change if
/// a mod ever ships one — see that constant's doc for why the shipped game has exactly one.
fn read_vehicles(assets: &Assets) -> Result<BTreeMap<String, VehicleAnim>, LogicError> {
    let mut rows: BTreeMap<String, VehicleAnim> = BTreeMap::new();
    for logical in VEHICLE_SPECIES_FILES {
        let path: PathBuf = assets.asset(logical);
        let bytes = std::fs::read(&path).map_err(|error| LogicError::Read { path, error })?;
        let table = Table::parse(logical, &bytes)?;
        for row in VehicleAnim::from_table(&table) {
            rows.insert(row.name.clone(), row);
        }
    }
    Ok(rows)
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

fn read_person(row: &Row<'_>) -> Result<PersonInfo, TableError> {
    Ok(PersonInfo {
        sys_name: row.required("sys_name")?.trim().to_owned(),
        name: row.required("name")?.trim().to_owned(),
        role: PersonRole::parse(row.required("type")?),
        health: row.i32("health")?,
        strength: row.i32("strength")?,
        dexterity: row.i32("dexterity")?,
        reaction: row.i32("reaction")?,
        accuracy: row.i32("accuracy")?,
        morale: row.i32("morale")?,
        wisdom: row.i32("wisdom")?,
        mechanics: row.i32("mechanics")?,
        sight_radius: row.i32("sight_radius")?,
        sight_angle: row.i32("sight_angle")?,
        experience: row.i32("experience")?,
        flame_res: row.i32("flame_res")?,
        electric_res: row.i32("electric_res")?,
        shock_res: row.i32("shock_res")?,
        base_levelup: row.i32("base_levelup")?,
        levelup_rise: row.i32("levelup_rise")?,
        fibre: row.f32("fibre")?,
        force: row.required("force")?.trim().to_owned(),
        description: optional_text(row, "description")?,
        animations: row.required("animations")?.trim().to_owned(),
        skin: row.required("skin")?.trim().to_owned(),
        suits: [
            row.required("Suit1")?.trim().to_owned(),
            row.required("Suit2")?.trim().to_owned(),
            row.required("Suit3")?.trim().to_owned(),
            row.required("Suit4")?.trim().to_owned(),
        ],
        scuba: optional_text(row, "Scuba")?,
        danger_points: row.i32("danger_points")?,
        shot_bones: split_bones(row.required("shot_bone")?),
        view_bone: row.required("view_bone")?.trim().to_owned(),
        rank: row.i32("rank")?,
        cannot_dismiss: parse_flag(row.required("cannot_dismiss")?),
        can_swap: parse_flag(row.required("can_swap")?),
        can_use_scuba: parse_flag(row.required("can_use_scuba")?),
    })
}

fn read_tech(row: &Row<'_>) -> Result<TechInfo, TableError> {
    Ok(TechInfo {
        sys_name: row.required("sys_name")?.trim().to_owned(),
        name: row.required("name")?.trim().to_owned(),
        size: TechSize::parse(row.required("size")?),
        kind: TechKind::parse(row.required("type")?),
        movepoints: row.i32("movepoints")?,
        basic_damage: TechDamage::parse(row, "basic_damage")?,
        additional_damage: TechDamage::parse(row, "additional_damage")?,
        death_damage: TechDamage::parse(row, "death_damage")?,
        death_radius: row.f32("death_radius")?,
        death_effect: text(row, "death_effect")?,
        range: row.f32("range")?,
        radius: row.f32("radius")?,
        accuracy: row.i32("accuracy")?,
        shots: row.i32("shots")?,
        quality: row.i32("quality")?,
        mp_shot: row.i32("mp_shot")?,
        shells_effect: text(row, "shells_effect")?,
        fall_off: row.i32("fall_off")?,
        weapon_icon: text(row, "weapon_icon")?,
        ammo_info: text(row, "ammo_info")?,
        skin: row.required("skin")?.trim().to_owned(),
        flash_effect: text(row, "flash_effect")?,
        trace_effect: text(row, "trace_effect")?,
        hit_effect: text(row, "hit_effect")?,
        shell: text(row, "shell")?,
        capacity: row.i32("capacity")?,
        dexterity: row.i32("dexterity")?,
        reaction: row.i32("reaction")?,
        sight_radius: row.i32("sight_radius")?,
        sight_angle: row.i32("sight_angle")?,
        drive: row.i32("drive")?,
        intelligence: row.i32("intelligence")?,
        armor: DamageType::parse(row.required("armor")?),
        health: row.i32("health")?,
        experience_for_kill: row.i32("expirience_for_kill")?,
        experience_for_hack: row.i32("expirience_for_hack")?,
        shot_sound: text(row, "shot_sound")?,
        move_sound: text(row, "move_sound")?,
        lazy_sound: text(row, "lazy_sound")?,
        damage_sound: text(row, "damage_sound")?,
        explode_sound: text(row, "explode_sound")?,
        engine_sound: text(row, "engine_sound")?,
        description: optional_text(row, "description")?,
        danger_points: row.i32("danger_points")?,
        shot_bones: split_bones(row.required("shot_bone")?),
        view_bone: optional_text(row, "view_bone")?,
    })
}

/// `-`/blank reads as `None`; anything else is kept trimmed. Distinct from [`text`]'s convention
/// (which normalizes `-` to `""`): used for columns where a caller needs to tell "nothing was
/// authored" from "an empty value was authored" (`description`, `Scuba`, `tech.txt`'s `view_bone`).
fn optional_text(row: &Row<'_>, column: &str) -> Result<Option<String>, TableError> {
    let value = row.required(column)?.trim();
    Ok((!value.is_empty() && value != "-").then(|| value.to_owned()))
}

/// A text column with the `items.rs` `-` "none" convention applied (dash reads as empty), for
/// columns this module does not otherwise distinguish "absent" from "empty" on.
fn text(row: &Row<'_>, column: &str) -> Result<String, TableError> {
    let value = row.required(column)?.trim();
    Ok(if value == "-" {
        String::new()
    } else {
        value.to_owned()
    })
}

/// `yes` / blank — the only two spellings the shipped corpus uses for `cannot_dismiss`, `can_swap`
/// and `can_use_scuba` (measured across all 166 `people.txt` rows).
fn parse_flag(value: &str) -> bool {
    value.trim().eq_ignore_ascii_case("yes")
}

/// `shot_bone` is a literal comma list (`"Bip01 Spine2,Bip01 Head"`, occasionally 3 entries — see
/// `rg`'s droid skeleton in the module doc); no shipped cell ever uses a `-` sentinel here (unlike
/// `species.rs`'s clip cells), but one is still filtered defensively.
fn split_bones(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|bone| !bone.is_empty() && *bone != "-")
        .map(str::to_owned)
        .collect()
}

/// Builds a `NotANumber`-shaped error for a malformed [`TechDamage`] cell. `table` is left empty,
/// matching `logic/items.rs`'s `percent` helper — [`Row`] does not expose its owning [`Table`]'s
/// name, and every caller here already has the column name and raw value to report.
fn malformed(row: &Row<'_>, column: &str, value: &str) -> TableError {
    TableError {
        table: String::new(),
        record: Some(row.number()),
        kind: TableErrorKind::NotANumber {
            column: column.to_owned(),
            value: value.to_owned(),
        },
    }
}

/// ⭐ KDR-119: код колонки `suit` из `armors.txt` — `[ДИЗ sub_535750]`: цепочка точных
/// сравнений `norm`→1, `suit1`→2, `suit2`→3, `suit3`→4, `suit4`→5, `scuba`→6; прочее у
/// оригинала бросает `CasusImprovisus`, порт даёт [`SuitCode::Norm`] с диагностикой
/// вызывающего (падать на гнилой строке данных хуже, чем рисовать базовый скин).
/// Поле записи брони — `ArmorInfo+0x64` (`[ДИЗ sub_53E580 @0x53EC52]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuitCode {
    /// `norm` — базовый скин.
    Norm,
    /// `suit1`..`suit4` — одноимённые колонки `people.txt`.
    Suit1,
    Suit2,
    Suit3,
    Suit4,
    /// `scuba` — колонка `Scuba`.
    Scuba,
}

/// Порядок перечисления = код оригинала минус один: индекс модели тела
/// `sub_5479D0(code) -> sub_449430(code-1)`.
impl SuitCode {
    #[must_use]
    pub fn parse(cell: &str) -> SuitCode {
        match cell.trim() {
            "suit1" => SuitCode::Suit1,
            "suit2" => SuitCode::Suit2,
            "suit3" => SuitCode::Suit3,
            "suit4" => SuitCode::Suit4,
            "scuba" => SuitCode::Scuba,
            // `norm` и всё неизвестное: у оригинала неизвестное -- `CasusImprovisus`.
            _ => SuitCode::Norm,
        }
    }

    /// Скин тела `person` для этой брони: `sub_5193A0` держит шесть строк подряд
    /// (+136 skin, +148 Suit1, +160 Suit2, +172 Suit3, +184 Suit4, +196 Scuba), выбор —
    /// `sub_548020` (бит 2): нет брони/`norm` -> `skin`, иначе одноимённая строка.
    #[must_use]
    pub fn body_skin<'a>(
        &self,
        skin: &'a str,
        suits: &'a [String; 4],
        scuba: Option<&'a str>,
    ) -> &'a str {
        match self {
            SuitCode::Norm => skin,
            SuitCode::Suit1 => &suits[0],
            SuitCode::Suit2 => &suits[1],
            SuitCode::Suit3 => &suits[2],
            SuitCode::Suit4 => &suits[3],
            // Пустая/отсутствующая `Scuba` (tony, oilrill) -- в оригинале пустая строка имени
            // модели; порт возвращяет базовый скин, чтобы не строить путь из пустоты.
            SuitCode::Scuba => match scuba {
                Some(s) if !s.is_empty() => s,
                _ => skin,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    /// ⭐ KDR-119: таблица suit-кодов -- [ДИЗ sub_535750] байт в байт.
    #[test]
    fn the_suit_column_parses_into_the_originals_six_codes() {
        assert_eq!(SuitCode::parse("norm"), SuitCode::Norm);
        assert_eq!(SuitCode::parse("suit1"), SuitCode::Suit1);
        assert_eq!(SuitCode::parse("suit2"), SuitCode::Suit2);
        assert_eq!(SuitCode::parse("suit3"), SuitCode::Suit3);
        assert_eq!(SuitCode::parse("suit4"), SuitCode::Suit4);
        assert_eq!(SuitCode::parse("scuba"), SuitCode::Scuba);
        assert_eq!(
            SuitCode::parse(" scuba "),
            SuitCode::Scuba,
            "ячейки читаются trim'ом"
        );
    }

    /// Выбор скина: [ДАН people.txt hacker_*] x [ДАН armors.txt suit]: nohomoto -> suit1 ->
    /// hacker_commando; mars_dril_m2 -> scuba -> hacker_space; без брони и в шлеме (все energy
    /// = norm) -- hacker_base.
    #[test]
    fn the_body_skin_follows_the_worn_armors_suit_code() {
        let suits = [
            "hacker_commando".to_owned(),
            "hacker_police".to_owned(),
            "hacker_sapper".to_owned(),
            "hacker_storm".to_owned(),
        ];
        let skin = "hacker_base";
        let scuba = Some("hacker_space".to_owned());

        assert_eq!(
            SuitCode::parse("norm").body_skin(skin, &suits, scuba.as_deref()),
            skin
        );
        assert_eq!(
            SuitCode::parse("suit1").body_skin(skin, &suits, scuba.as_deref()),
            "hacker_commando"
        );
        assert_eq!(
            SuitCode::parse("suit4").body_skin(skin, &suits, scuba.as_deref()),
            "hacker_storm"
        );
        assert_eq!(
            SuitCode::parse("scuba").body_skin(skin, &suits, scuba.as_deref()),
            "hacker_space"
        );
        // tony/oilrill: колонки Scuba нет -- скафандр остаётся в базовом скине.
        assert_eq!(
            SuitCode::parse("scuba").body_skin(skin, &suits, None),
            skin,
            "пустая Scuba не превращается в пустое имя модели"
        );
    }

    use super::*;

    /// M9.7: a vehicle's `tech.txt` row becomes the weapon the shot pipeline reads, column for
    /// column. Pinned on `patrol_drone`'s real numbers, because they are the awkward case: its
    /// whole gun lives in the ADDITIONAL damage pair and its range is fractional.
    #[test]
    fn a_tech_row_becomes_the_weapon_the_shot_pipeline_reads() {
        use crate::logic::items::DamageType;

        let drone = TechInfo {
            sys_name: "patrol_drone".to_owned(),
            name: "П.дрон".to_owned(),
            basic_damage: TechDamage {
                amount: 0,
                damage_type: DamageType::None,
            },
            additional_damage: TechDamage {
                amount: 41,
                damage_type: DamageType::Shock,
            },
            range: 5.5,
            accuracy: 80,
            quality: 30,
            mp_shot: 15,
            // `patrol_drone`'s own shipped cell.
            shot_sound: "tech/patrol_drone_s".to_owned(),
            move_sound: "tech/patrol_drone_m".to_owned(),
            ..TechInfo::default()
        };

        let weapon = drone.as_weapon();
        assert_eq!(weapon.mp_to_shot, 15);
        assert_eq!(weapon.basic_damage, 0);
        assert_eq!(weapon.basic_damage_type, DamageType::None);
        assert_eq!(weapon.additional_damage, 41);
        assert_eq!(weapon.additional_damage_type, DamageType::Shock);
        assert_eq!(weapon.basic_accuracy_percent, 80);
        assert_eq!(weapon.basic_quality, 30);
        // `weapons.txt` keeps range as an integer, so `5.5` truncates -- the same direction the
        // engine's own `(int)` cast goes.
        assert_eq!(weapon.range, 5);
        // One shot per pull: `tech.txt`'s `shots` is a magazine size, not a burst length.
        assert_eq!(weapon.qty_in_aim_shot, 1);
        assert_eq!(weapon.qty_in_auto_shot, 0);
        // The identity travels, so a log line about the shot names the vehicle.
        assert_eq!(weapon.common.sys_name, "patrol_drone");
        // ...and so does the one sound column `tech.txt` shares with `weapons.txt`, which is what
        // makes a drone's shot audible. `autoshot_sound` has NO tech column and must stay empty
        // rather than being filled from `shot_sound`.
        assert_eq!(weapon.shot_sound, "tech/patrol_drone_s");
        assert_eq!(weapon.autoshot_sound, "");
        assert_eq!(
            crate::logic::sound::variant_path(&weapon.shot_sound),
            "sounds/tech/patrol_drone_s.wav"
        );
        // `move_sound` is a different column and a different event; it must not leak in here.
        assert_ne!(weapon.shot_sound, drone.move_sound);
    }

    fn row_of(header: &str, record: &str) -> Table {
        Table::parse("t.txt", format!("{header}\r\n{record}\r\n").as_bytes()).expect("parse")
    }

    #[test]
    fn person_role_covers_the_shipped_spellings() {
        for (text, expected) in [
            ("hero", PersonRole::Hero),
            ("antihero", PersonRole::Antihero),
            ("civilian", PersonRole::Civilian),
            ("enemy", PersonRole::Enemy),
        ] {
            assert_eq!(PersonRole::parse(text), expected);
        }
        assert_eq!(PersonRole::parse("robot"), PersonRole::Unknown);
    }

    #[test]
    fn reads_a_person_row_including_the_multi_bone_shot_list() {
        // `rg`'s worked shape from the real table: a 3-bone shot_bone list, self-referential skin
        // and suits, and an empty Scuba (rare but shipped: tony/oilrill do the same).
        let table = row_of(
            "sys_name\tname\ttype\thealth\tstrength\tdexterity\treaction\taccuracy\tmorale\t\
wisdom\tmechanics\tsight_radius\tsight_angle\texperience\tflame_res\telectric_res\tshock_res\t\
base_levelup\tlevelup_rise\tfibre\tforce\tdescription\tanimations\tskin\tSuit1\tSuit2\tSuit3\t\
Suit4\tScuba\tdanger_points\tshot_bone\tview_bone\trank\tcannot_dismiss\tcan_swap\tcan_use_scuba",
            "rg\tRG 1413\tantihero\t30\t30\t30\t0\t10\t70\t110\t0\t8\t120\t-900\t0\t0\t0\t1\t1\t\
0.7\tgoverment\t-\tscripts/species/rg.txt\trg\trg\trg\trg\trg\t\t0\tBone06,Bone07,Bone09\t\
Bone09\t0\t\tyes\tyes",
        );
        let person = read_person(&table.row(0).expect("row")).expect("person");
        assert_eq!(person.sys_name, "rg");
        assert_eq!(person.role, PersonRole::Antihero);
        assert_eq!(person.experience, -900);
        assert_eq!(person.fibre, 0.7);
        assert_eq!(person.description, None, "the table writes '-'");
        assert_eq!(
            person.shot_bones,
            ["Bone06", "Bone07", "Bone09"],
            "a 3-bone shot list must not be truncated to 2"
        );
        assert_eq!(person.view_bone, "Bone09");
        assert_eq!(person.scuba, None, "blank Scuba cell");
        assert!(!person.cannot_dismiss);
        assert!(person.can_swap);
        assert!(person.can_use_scuba);
        assert_eq!(person.suits, ["rg", "rg", "rg", "rg"]);
    }

    /// M10: `sub_513780`'s own codes. The order is `tiny`, `huge`, `small`, `large` — the point of
    /// pinning it is that it is NOT the order the words suggest, and reading it as one would give
    /// `huge` and `small` each other's footprints.
    #[test]
    fn the_tech_size_codes_are_the_engines_own_out_of_order_numbering() {
        assert_eq!(TechSize::Tiny.code(), Some(0));
        assert_eq!(TechSize::Huge.code(), Some(1));
        assert_eq!(TechSize::Small.code(), Some(2));
        assert_eq!(TechSize::Large.code(), Some(3));
        assert_eq!(TechSize::Unknown.code(), None);
        assert_ne!(
            TechSize::Small.code(),
            Some(1),
            "the rejected ordinal reading: small is NOT code 1, huge is"
        );
    }

    /// `sub_55B580`'s two nested tests, applied to those codes — one cell, seven, or nineteen.
    #[test]
    fn a_size_becomes_one_seven_or_nineteen_cells() {
        assert_eq!(TechSize::Tiny.occupied_rings(), 0);
        assert_eq!(TechSize::Small.occupied_rings(), 1);
        assert_eq!(TechSize::Large.occupied_rings(), 2);
        assert_eq!(
            TechSize::Huge.occupied_rings(),
            2,
            "code 1 fails both `!= 0` and `!= 2`, so huge takes both rings like large"
        );
        assert_eq!(TechSize::Unknown.occupied_rings(), 0);
        for (size, cells) in [
            (TechSize::Tiny, 1),
            (TechSize::Small, 7),
            (TechSize::Large, 19),
            (TechSize::Huge, 19),
        ] {
            assert_eq!(
                crate::logic::hex::footprint(9, 12, size.occupied_rings()).len(),
                cells,
                "{size:?}"
            );
        }
    }

    #[test]
    fn reads_a_tech_row_including_the_combined_damage_cells() {
        // guard_drone's worked shape: `none` additional damage (no comma), a comma-typed basic
        // and death damage, and a float death_radius/range/radius.
        let table = row_of(
            "sys_name\tname\tsize\ttype\tmovepoints\tbasic_damage\tadditional_damage\t\
death_damage\tdeath_radius\tdeath_effect\trange\tradius\taccuracy\tshots\tquality\tmp_shot\t\
shells_effect\tfall_off\tweapon_icon\tammo_info\tskin\tflash_effect\ttrace_effect\thit_effect\t\
shell\tcapacity\tdexterity\treaction\tsight_radius\tsight_angle\tdrive\tintelligence\tarmor\t\
health\texpirience_for_kill\texpirience_for_hack\tshot_sound\tmove_sound\tlazy_sound\t\
damage_sound\texplode_sound\tengine_sound\tdescription\tdanger_points\tshot_bone\tview_bone",
            "guard_drone\tOh.dron\ttiny\trobot\t50\t8,strike\tnone\t12,strike\t3.3\t\
hit_small_explosion\t12\t0.1\t70\t12\t3\t20\tshell_0_4\t0\tweapons/bot_b_gun\t-\tbot_mark_b\t\
flash_small_flame\ttrace_line_orange\thit_small_smoke\t0.1;0.1;0.1\t0\t60\t60\t22\t270\t0\t75\t\
strike\t80\t120\t200\ttech/mark_b_s\ttech/mark_b_m\t\ttech/guard_drone_d\t\ttech/guard_bot_e\t\
-\t20\tBot_b_body\tBot_b_body",
        );
        let tech = read_tech(&table.row(0).expect("row")).expect("tech");
        assert_eq!(tech.sys_name, "guard_drone");
        assert_eq!(tech.size, TechSize::Tiny);
        assert_eq!(tech.kind, TechKind::Robot);
        assert_eq!(
            tech.basic_damage,
            TechDamage {
                amount: 8,
                damage_type: DamageType::Strike
            }
        );
        assert_eq!(
            tech.additional_damage,
            TechDamage {
                amount: 0,
                damage_type: DamageType::None
            },
            "the bare literal 'none' must parse, not fail as a missing comma"
        );
        assert_eq!(
            tech.death_damage,
            TechDamage {
                amount: 12,
                damage_type: DamageType::Strike
            }
        );
        assert_eq!(tech.death_radius, 3.3);
        assert_eq!(tech.range, 12.0);
        assert_eq!(tech.radius, 0.1);
        assert_eq!(tech.armor, DamageType::Strike);
        assert_eq!(tech.ammo_info, "", "a dash reads as empty, not literal '-'");
        assert_eq!(tech.shot_bones, ["Bot_b_body"]);
        assert_eq!(tech.view_bone, Some("Bot_b_body".to_owned()));
    }

    #[test]
    fn tech_txt_blank_shot_and_view_bones_read_as_absent() {
        // gate_1's worked shape: both bone columns blank (a gate has nothing to aim from).
        let table = row_of(
            "sys_name\tbasic_damage\tadditional_damage\tdeath_damage\tarmor\tshot_bone\t\
view_bone",
            "gate_1\tnone\tnone\t5,strike\tnone\t\t",
        );
        let row = table.row(0).expect("row");
        assert!(split_bones(row.get("shot_bone").unwrap_or_default()).is_empty());
        assert_eq!(optional_text(&row, "view_bone").unwrap(), None);
    }

    #[test]
    fn a_malformed_damage_cell_without_a_comma_is_an_error() {
        let table = row_of("sys_name\tbasic_damage", "x\tstrike");
        let error = TechDamage::parse(&table.row(0).expect("row"), "basic_damage").unwrap_err();
        assert_eq!(
            error.kind,
            TableErrorKind::NotANumber {
                column: "basic_damage".to_owned(),
                value: "strike".to_owned()
            }
        );
    }

    #[test]
    fn split_bones_drops_blank_and_dash_pieces_and_trims_whitespace() {
        assert_eq!(
            split_bones(" Bip01 Spine2 , Bip01 Head "),
            ["Bip01 Spine2", "Bip01 Head"]
        );
        assert!(split_bones("").is_empty());
        assert!(split_bones("-").is_empty());
    }

    #[test]
    fn parse_flag_only_recognizes_yes() {
        assert!(parse_flag("yes"));
        assert!(parse_flag(" yes "));
        assert!(!parse_flag(""));
        assert!(!parse_flag("no"));
    }
}
