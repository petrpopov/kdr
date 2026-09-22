//! `Scripts/pol/unit_inv.txt` — the movement/turn/accuracy/grenade constant sheet `sub_531020`
//! reads with its own hardcoded `if (name == "...") ... else if (...) ...` name chain, one row at
//! a time. **Not** one of the 18 `Scripts/Logic/*.txt` tables [`super::tables::LOGIC_TABLES`]
//! enumerates — a different directory (`Scripts/pol/`, not `Scripts/Logic/`), a different shape
//! (three columns, NO header row at all: `name<TAB>value<TAB>comment`), and its own bespoke
//! loader in the original — so it gets its own reader here rather than being bent into
//! [`super::table::Table`], whose whole contract (named columns, a header row) this file simply
//! does not have.
//!
//! # Scope: 33 of the shipped 39 rows
//!
//! The file carries 39 non-blank rows (measured directly against the shipped file; see
//! `tests/logic_movepoints.rs`'s own corpus gate) covering FOUR unrelated subsystems: movement
//! (this module's first 11 keys, M5.5a's whole scope), ranged accuracy (`accuracy_*`, 15 keys),
//! grenade throwing (`grenade_*` plus `explosion_damage_base`, 8 keys — M6's own addition, unblocking
//! M6.3/M6.4/M6.6), and a handful of character-creation stat caps this crate does not model at all
//! (`dexterity_max`, `strength+dexterity_max`, `strength+wisdom_max`, `strength+accuracy_max`,
//! `accuracy+drive_max`) plus one gore flag (`all_visible_when_moves_unlimited`) that is not
//! combat math — those 6 stay unrecognized. The second gore flag, `blood`, is typed since the
//! death-decal contract (gate of `sub_546CC0`'s `hit_blood_spot`). [`UnitInv`] types 33 of the 39
//! keys; every other row is still READ (so a malformed LINE anywhere in the file fails the whole
//! load loudly, not just the rows this module happens to want) but not kept.
//!
//! # `accuracy_*`/`grenade_*`/`explosion_damage_base`: proven raw, by exhaustive disassembly
//!
//! Unlike `turn_angle_for_1mp` (see below), none of the 21 combat-math keys added on top of the
//! original 11 movement keys carry ANY transform in the original loader (`sub_531020`,
//! `0x531020`–`0x53239F`). This is not a per-key spot check: `python3 tools/pe_disasm.py
//! ~/.cache/kdr-recon/kdgame/bin/kdgame.exe 0x531020 0x532400` disassembles the WHOLE function, and
//! grepping that output for `mulss|divss|addss|subss|cvtsi2ss|cvttss2si` returns exactly ONE hit in
//! the entire function body — the `turn_angle_for_1mp` multiply at `0x5313bd`. Every other float
//! store in the function (all 19 `f32` keys below) is a bare `call sub_41B580` (a
//! `stringstream >> float` parser — confirmed from its own decompiled signature) immediately
//! followed by `fstp`/`movss` straight to the field's storage `dword_...`, with no arithmetic
//! between parse and store. `grenade_max_bounce` (the one `i32` among the 21) goes through
//! `sub_4060B0` (`stringstream >> int`) and a bare `mov`, the same pattern
//! `mps_for_pose_change`/`movepoints_for_use` already used. This also settles the type of the four
//! keys that LOOK integer-valued in the file (`accuracy_fall_factor` = `1`, `grenade_throw_factor1`
//! = `7`, `grenade_throw_factor3`/`grenade_throw_factor4` = `10`, `grenade_accuracy_factor` = `90`,
//! `explosion_damage_base` = `70`): the original still runs them through the FLOAT parser and stores
//! them as `f32`, so this port does too, rather than going by the file's own decimal-point-free
//! spelling.
//!
//! # Unknown key handling: diagnostic, not silent, and not an error
//!
//! The original's own loader is a chain of `if (name == "dexterity_max") ... else if (name ==
//! "strength+dexterity_max") ...` — a row whose name matches NONE of its branches is simply never
//! written anywhere, with no log line, no error, nothing observable at all. This reader keeps that
//! same "does not fail the load" behaviour for a row [`UnitInv`] does not (yet) need — the 5
//! `*_max` stat caps and the `all_visible_when_moves_unlimited` flag are scope this module
//! has not grown into (character creation and a gore toggle, not combat math), not a fault — but
//! does NOT throw it away as silently as the original does: every unrecognized name is collected
//! into [`UnitInvLoad::unrecognized`] instead, matching this crate's general "diagnose, don't drop"
//! convention ([`super::inventory::Instantiated::unresolved`],
//! [`super::spawn_runtime::SpawnProblem`]) — so a session that extends [`UnitInv`] with a 12th
//! field can grep this crate's own test output for "was this key already being silently read and
//! ignored" instead of re-deriving the file's full key list by hand.
//!
//! A row this module DOES need that is simply ABSENT from the file is a different, harder failure.
//! The original's own loader initializes each of its class fields to a hardcoded default BEFORE
//! reading the file (a default this port has not recovered — there is no value for, say,
//! `hex_cost_factor2` this crate could invent that would not silently misrepresent the shipped
//! balance), so a missing REQUIRED row is [`UnitInvError::MissingKey`], a hard error, rather than a
//! fabricated `0.0`/`None`.
//!
//! # `turn_angle_for_1mp` is kept in the file's own unit; halving is `movepoints`'s job
//!
//! The raw file value (`90.0`) is kept verbatim in [`UnitInv::turn_angle_for_1mp`] — turning it
//! into a per-MP RADIAN threshold ([`UnitInv::turn_threshold_radians`]) belongs to this struct
//! (the constant the disassembly actually stores, `π/360`, is a property of THIS file's own
//! column, not of the turn-cost formula that consumes it), but [`super::movepoints::turn_cost`]'s
//! own doc carries the disassembly evidence and the corpus/mutation tests that pin the halving.

use mll_core::text::decode_cp1251;
use std::error::Error;
use std::fmt;
use std::path::PathBuf;

use crate::shell::Assets;

/// Logical path of the shipped file this module reads — `Scripts/pol/`, NOT `Scripts/Logic/` (see
/// the module doc).
pub const UNIT_INV_LOGICAL_PATH: &str = "Scripts/pol/unit_inv.txt";

/// The built-in value of [`UnitInv::damage_fall_off_factor`], which the shipped file never
/// overrides because it ships no such row.
///
/// PROVED BY DATA, read as bytes out of the image: VA `0x703F0C` holds `00 00 20 41` = `10.0f`.
/// (The neighbouring `0x703F3C`, `grenade_distance_factor`, holds `00 00 00 40` = `2.0f` in the
/// image and IS overridden by the shipped file's `3.3` — which is why a default is not a licence to
/// stop reading the file.)
pub const DAMAGE_FALL_OFF_FACTOR_DEFAULT: f32 = 10.0;

/// The built-in value of [`UnitInv::movepoints_for_shipment`] — the shipped file carries no
/// `movepoints_for_shipment` row, and the original's own global `dword_703F4C` lives in BSS:
/// zero until `sub_531020` writes it, which on the shipped data never happens. Zero is the
/// value the original RUNS with, not a placeholder of this port.
pub const MOVEPOINTS_FOR_SHIPMENT_DEFAULT: i32 = 0;

/// The built-in value of [`UnitInv::movepoints_for_landing`] — the same BSS story as
/// [`MOVEPOINTS_FOR_SHIPMENT_DEFAULT`], for the original's own global `dword_703F50`.
pub const MOVEPOINTS_FOR_LANDING_DEFAULT: i32 = 0;

/// 33 of `Scripts/pol/unit_inv.txt`'s 39 rows — see the module doc for why this is 33 (not 39), and
/// for the unknown/missing-key rules. Every field name matches the shipped `name` column verbatim
/// (`hex_cost_factor1`, not a Rust-cased rename), so a reader cross-checking this struct against
/// the file does not have to translate names.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UnitInv {
    pub hex_cost_factor1: f32,
    pub hex_cost_factor2: f32,
    pub hex_cost_factor3: f32,
    pub hex_cost_run_factor: f32,
    pub hex_cost_crouch_factor: f32,
    /// Raw file value, in the file's own unit — NOT yet the per-MP radian threshold
    /// [`super::movepoints::turn_cost`] actually consumes. See [`Self::turn_threshold_radians`].
    pub turn_angle_for_1mp: f32,
    pub mps_for_pose_change: i32,
    pub max_weight_factor: f32,
    pub mps_for_turn_strength_factor: f32,
    pub mps_for_turn_weight_factor: f32,
    pub movepoints_for_use: i32,

    /// KDR-144: цена посадки в технику — глобал `dword_703F4C`, писатель которого — лоадер
    /// `sub_531020` по ключу `"movepoints_for_shipment"`
    /// (`[ДИЗ 0x532128: mov dword_703F4C, eax]`; соседи `movepoints_for_use`/`_landing`/`_swap`).
    ///
    /// **Единственный ключ этой пары, которого в шипнутом файле НЕТ** (измерено: в 39 строках
    /// `Scripts/pol/unit_inv.txt` КДР такого имени нет, как и `_landing`/`_swap`) — поэтому у
    /// него фолбэк, а не [`UnitInvError::MissingKey`]: у оригинала глобал лежит в BSS и до
    /// записи лоадером равен нулю, то есть **посадка на шипнутых данных бесплатна**, и
    /// UI-гейт `gf_no_mps` на неё не срабатывает ([`MOVEPOINTS_FOR_SHIPMENT_DEFAULT`]).
    /// Разведка — `docs/audit/2026-09-09-kdr-vehicle-driving-and-mp.md` §1.
    pub movepoints_for_shipment: i32,
    /// KDR-144: цена высадки из техники — глобал `dword_703F50`, тот же лоадер
    /// (`sub_5AD740` кладёт его в `UpdateMPDrv` активности выхода `0x34`). В шипнутом файле
    /// ключа нет — фолбэк ноль по той же BSS-причине, что и у
    /// [`Self::movepoints_for_shipment`] ([`MOVEPOINTS_FOR_LANDING_DEFAULT`]).
    pub movepoints_for_landing: i32,

    // -- Ranged accuracy constants (M6.3/M6.4) -- the shipped file's own comment column spells the
    // formula this whole group feeds (`Scripts/pol/unit_inv.txt` row 16): `accuracy =
    // ACF * (AUF * unit_accuracy - AAF * fall_off * (dist*ADF)^ADP) * (AWV - weapon_accuracy/AWF)`.
    // Every field here is proven raw (`sub_41B580` float-parse, bare `movss` store, no arithmetic in
    // between) by the module doc's exhaustive `mulss|divss|addss|subss` grep over the whole loader.
    pub accuracy_common_factor: f32,
    pub accuracy_unit_factor: f32,
    pub accuracy_ammo_factor: f32,
    pub accuracy_distance_factor: f32,
    pub accuracy_distance_power: f32,
    pub accuracy_weapon_value: f32,
    pub accuracy_weapon_factor: f32,
    /// `accuracy = accuracy + accuracy * accuracy_sit_factor` (shipped comment) — the sitting/crouch
    /// accuracy bonus.
    pub accuracy_sit_factor: f32,
    /// `accuracy = accuracy / snapshot_accuracy_factor` (shipped comment) — divisor, not multiplier;
    /// the field itself is stored raw (see the module doc's disassembly proof), the division belongs
    /// to whichever M6.4 caller applies the formula.
    pub snapshot_accuracy_factor: f32,
    /// `accuracy = accuracy / autoshot_accuracy_factor` (shipped comment), mirroring
    /// [`Self::snapshot_accuracy_factor`].
    pub autoshot_accuracy_factor: f32,
    /// `accuracy = accuracy - accuracy_fall_factor * dist` (shipped comment). The file spells this
    /// row's value as a decimal-point-free `1`, but the original's loader still runs it through the
    /// FLOAT parser and stores it as `f32` — see the module doc's disassembly proof.
    pub accuracy_fall_factor: f32,
    pub accuracy_min_scatter: f32,
    pub accuracy_max_scatter: f32,
    /// `damage = basic_damage - dist * damage_falloff / damage_fall_off_factor` — the divisor
    /// `sub_527130` applies (`0x00527142 divss xmm1, dword ptr [0x703F0C]`), read by
    /// `logic::ai_node::HexComparator::assault_prefers`.
    ///
    /// **The ONE key of this struct the shipped file does not carry**, and therefore the one with a
    /// recovered default instead of a [`UnitInvError::MissingKey`]. The name is
    /// `sub_531020`'s own literal for `dword_703F0C`; the shipped 39 rows have no
    /// `damage_fall_off_factor` line, so the image's built-in stands — and it IS recovered here,
    /// which is exactly the condition the module doc sets for defaulting rather than erroring:
    /// the four bytes at VA `0x703F0C` are `00 00 20 41` = `10.0f`
    /// ([`DAMAGE_FALL_OFF_FACTOR_DEFAULT`]), read out of the image, not out of Hex-Rays.
    pub damage_fall_off_factor: f32,

    // -- Grenade throwing constants (M6.6) -- `grenade_throw_factor1..4` feed the shipped comment's
    // own formula (row 28): `r = (GTF1 - GTF2*(dexterity-GTF3))*dist/GTF4`. Like the accuracy group,
    // every field here (including the four that look integer-valued in the file) is proven raw by
    // the same exhaustive disassembly grep; see the module doc.
    /// Integer in BOTH the file (`1`) and the original's own storage — the ONE key in this group
    /// parsed with `sub_4060B0` (`stringstream >> int`, bare `mov` store) rather than the float
    /// parser every other key in this struct (besides the other `i32` movement fields above) uses.
    pub grenade_max_bounce: i32,
    /// File spells this `7` (no decimal point), but the original loader parses it as `f32` anyway —
    /// see the module doc's disassembly proof.
    pub grenade_throw_factor1: f32,
    pub grenade_throw_factor2: f32,
    /// File spells this `10` (no decimal point), but the original loader parses it as `f32` anyway —
    /// see the module doc's disassembly proof.
    pub grenade_throw_factor3: f32,
    /// File spells this `10` (no decimal point), but the original loader parses it as `f32` anyway —
    /// see the module doc's disassembly proof.
    pub grenade_throw_factor4: f32,
    /// `accuracy = grenade_accuracy_factor / dist` (shipped comment). File spells this `90` (no
    /// decimal point), but the original loader parses it as `f32` anyway — see the module doc's
    /// disassembly proof.
    pub grenade_accuracy_factor: f32,
    /// `max_throw_distance = strength / grenade_distance_factor` (shipped comment).
    pub grenade_distance_factor: f32,

    /// Explosion base damage constant. File spells this `70` (no decimal point), but the original
    /// loader parses it as `f32` anyway — see the module doc's disassembly proof. (`sub_531020` also
    /// reads a sibling `explosion_damage_factor` key at `0x70FC44` that this file never ships a row
    /// for — out of this struct's scope, since [`UnitInvLoad::unrecognized`] only ever lists names
    /// this reader actually SAW in the file, and that name never appears in the shipped 39 rows.)
    pub explosion_damage_base: f32,
    /// ⭐ Кровь (контракт разведки `sub_546CC0`): гейт декали смерти `hit_blood_spot` — с
    /// ненулевым флагом обе человеческие стратегии гибели кладут под телом большое пятно
    /// крови, с нулевым — нет (`crate::level::scene::GameScene::lay_corpse`). Файл шипнет `1`
    /// (строка 38 из 39), тип тот же, что у всех прочих ключей этой группы, кроме названных
    /// `i32` движения: `sub_41B580` float-парсер — прецедент `accuracy_fall_factor`.
    pub blood: f32,
}

impl UnitInv {
    /// `turn_angle_for_1mp * (π/360)` — the constant the disassembly actually stores (`0x3C0EFA35`,
    /// confirmed to occur exactly once in the binary; `π/180` occurs zero times), which HALVES the
    /// file's own angle: at the shipped `90.0` this returns `π/4` (45°), not `π/2` (90°). See
    /// [`super::movepoints::turn_cost`]'s own doc for the formula this feeds and the tests that pin
    /// the halving against the `π/180` mix-up.
    #[must_use]
    pub fn turn_threshold_radians(&self) -> f32 {
        self.turn_angle_for_1mp * (std::f32::consts::PI / 360.0)
    }
}

/// What [`load`] returns: the 33 typed fields, plus every row name this reader saw but does not
/// currently type — see the module doc's "unknown key handling" section for why this is a
/// diagnostic, not silently dropped and not an error.
#[derive(Debug, Clone, PartialEq)]
pub struct UnitInvLoad {
    pub inv: UnitInv,
    /// Row names outside [`UnitInv`]'s own fields, in file order. Non-empty on the real shipped
    /// file today (6 rows: the 5 `*_max` stat caps plus `all_visible_when_moves_unlimited` —
    /// see `tests/logic_movepoints.rs`'s own corpus gate for the exact list) — an EMPTY list here
    /// would mean the file shrank to exactly this module's own scope, not that something broke.
    pub unrecognized: Vec<String>,
}

/// Why [`load`] could not produce a [`UnitInvLoad`].
#[derive(Debug, Clone, PartialEq)]
pub enum UnitInvError {
    Read {
        path: PathBuf,
        error: String,
    },
    /// A non-blank line did not split into at least `name<TAB>value`.
    MalformedLine {
        line: usize,
        text: String,
    },
    /// One of [`UnitInv`]'s 32 required keys never appeared in the file at all — see the module
    /// doc for why this is a hard error rather than a fabricated default.
    MissingKey {
        key: &'static str,
    },
    NotANumber {
        key: &'static str,
        value: String,
    },
}

impl fmt::Display for UnitInvError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UnitInvError::Read { path, error } => {
                write!(formatter, "cannot read {}: {error}", path.display())
            }
            UnitInvError::MalformedLine { line, text } => {
                write!(
                    formatter,
                    "unit_inv.txt line {line}: malformed row {text:?}"
                )
            }
            UnitInvError::MissingKey { key } => {
                write!(formatter, "unit_inv.txt: missing required key {key:?}")
            }
            UnitInvError::NotANumber { key, value } => {
                write!(
                    formatter,
                    "unit_inv.txt: key {key:?} is not a number: {value:?}"
                )
            }
        }
    }
}

impl Error for UnitInvError {}

/// Read and parse [`UNIT_INV_LOGICAL_PATH`] through the asset overlays, exactly the way
/// [`super::tables::load_logic_table`] does for `Scripts/Logic/` — same overlay resolution, own
/// file shape.
pub fn load(assets: &Assets) -> Result<UnitInvLoad, UnitInvError> {
    let path = assets.asset(UNIT_INV_LOGICAL_PATH);
    let bytes = std::fs::read(&path).map_err(|error| UnitInvError::Read {
        path: path.clone(),
        error: error.to_string(),
    })?;
    build(&parse_rows(&bytes)?)
}

/// Splits the decoded file into `(name, value)` pairs, in file order, skipping blank lines (the
/// file's own trailing blank line included) — the comment column is read (so a malformed line
/// missing even a value column is still caught) but never kept, since nothing in this module needs
/// it.
fn parse_rows(bytes: &[u8]) -> Result<Vec<(String, String)>, UnitInvError> {
    let text = decode_cp1251(bytes);
    let mut rows = Vec::new();
    // The file is CRLF throughout (measured), but a bare LF is tolerated the same way
    // `logic::table` tolerates one for a hand-edited (unix-saved) file.
    for (offset, raw_line) in text.split('\n').enumerate() {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        if line.trim().is_empty() {
            continue;
        }
        let mut fields = line.splitn(3, '\t');
        // `splitn` on a non-empty string always yields at least one item.
        let name = fields.next().expect("non-empty line yields a first field");
        let Some(value) = fields.next() else {
            return Err(UnitInvError::MalformedLine {
                line: offset + 1,
                text: line.to_owned(),
            });
        };
        rows.push((name.trim().to_owned(), value.trim().to_owned()));
    }
    Ok(rows)
}

/// Types [`parse_rows`]'s output into a [`UnitInvLoad`] — split out from [`load`] so a unit test
/// can exercise the field-matching/error rules without touching disk.
fn build(rows: &[(String, String)]) -> Result<UnitInvLoad, UnitInvError> {
    let mut hex_cost_factor1 = None;
    let mut hex_cost_factor2 = None;
    let mut hex_cost_factor3 = None;
    let mut hex_cost_run_factor = None;
    let mut hex_cost_crouch_factor = None;
    let mut turn_angle_for_1mp = None;
    let mut mps_for_pose_change = None;
    let mut max_weight_factor = None;
    let mut mps_for_turn_strength_factor = None;
    let mut mps_for_turn_weight_factor = None;
    let mut movepoints_for_use = None;
    let mut movepoints_for_shipment = None;
    let mut movepoints_for_landing = None;
    let mut accuracy_common_factor = None;
    let mut accuracy_unit_factor = None;
    let mut accuracy_ammo_factor = None;
    let mut accuracy_distance_factor = None;
    let mut accuracy_distance_power = None;
    let mut accuracy_weapon_value = None;
    let mut accuracy_weapon_factor = None;
    let mut accuracy_sit_factor = None;
    let mut snapshot_accuracy_factor = None;
    let mut autoshot_accuracy_factor = None;
    let mut accuracy_fall_factor = None;
    let mut accuracy_min_scatter = None;
    let mut accuracy_max_scatter = None;
    let mut grenade_max_bounce = None;
    let mut grenade_throw_factor1 = None;
    let mut grenade_throw_factor2 = None;
    let mut grenade_throw_factor3 = None;
    let mut grenade_throw_factor4 = None;
    let mut grenade_accuracy_factor = None;
    let mut grenade_distance_factor = None;
    let mut explosion_damage_base = None;
    let mut damage_fall_off_factor = None;
    let mut blood = None;
    let mut unrecognized = Vec::new();

    for (name, value) in rows {
        // `number`/`integer` take a `&'static str` key for the error message, so every arm names
        // its own literal rather than reusing the borrowed `name` (which only lives as long as
        // `rows`) -- this doubles as the exhaustive "one literal per known key" list the match
        // itself already needs.
        match name.as_str() {
            "hex_cost_factor1" => hex_cost_factor1 = Some(number("hex_cost_factor1", value)?),
            "hex_cost_factor2" => hex_cost_factor2 = Some(number("hex_cost_factor2", value)?),
            "hex_cost_factor3" => hex_cost_factor3 = Some(number("hex_cost_factor3", value)?),
            "hex_cost_run_factor" => {
                hex_cost_run_factor = Some(number("hex_cost_run_factor", value)?);
            }
            "hex_cost_crouch_factor" => {
                hex_cost_crouch_factor = Some(number("hex_cost_crouch_factor", value)?);
            }
            "turn_angle_for_1mp" => turn_angle_for_1mp = Some(number("turn_angle_for_1mp", value)?),
            "mps_for_pose_change" => {
                mps_for_pose_change = Some(integer("mps_for_pose_change", value)?);
            }
            "max_weight_factor" => max_weight_factor = Some(number("max_weight_factor", value)?),
            "mps_for_turn_strength_factor" => {
                mps_for_turn_strength_factor = Some(number("mps_for_turn_strength_factor", value)?);
            }
            "mps_for_turn_weight_factor" => {
                mps_for_turn_weight_factor = Some(number("mps_for_turn_weight_factor", value)?);
            }
            "movepoints_for_use" => {
                movepoints_for_use = Some(integer("movepoints_for_use", value)?)
            }
            "movepoints_for_shipment" => {
                movepoints_for_shipment = Some(integer("movepoints_for_shipment", value)?);
            }
            "movepoints_for_landing" => {
                movepoints_for_landing = Some(integer("movepoints_for_landing", value)?);
            }
            "accuracy_common_factor" => {
                accuracy_common_factor = Some(number("accuracy_common_factor", value)?);
            }
            "accuracy_unit_factor" => {
                accuracy_unit_factor = Some(number("accuracy_unit_factor", value)?);
            }
            "accuracy_ammo_factor" => {
                accuracy_ammo_factor = Some(number("accuracy_ammo_factor", value)?);
            }
            "accuracy_distance_factor" => {
                accuracy_distance_factor = Some(number("accuracy_distance_factor", value)?);
            }
            "accuracy_distance_power" => {
                accuracy_distance_power = Some(number("accuracy_distance_power", value)?);
            }
            "accuracy_weapon_value" => {
                accuracy_weapon_value = Some(number("accuracy_weapon_value", value)?);
            }
            "accuracy_weapon_factor" => {
                accuracy_weapon_factor = Some(number("accuracy_weapon_factor", value)?);
            }
            "accuracy_sit_factor" => {
                accuracy_sit_factor = Some(number("accuracy_sit_factor", value)?);
            }
            "snapshot_accuracy_factor" => {
                snapshot_accuracy_factor = Some(number("snapshot_accuracy_factor", value)?);
            }
            "autoshot_accuracy_factor" => {
                autoshot_accuracy_factor = Some(number("autoshot_accuracy_factor", value)?);
            }
            "accuracy_fall_factor" => {
                accuracy_fall_factor = Some(number("accuracy_fall_factor", value)?);
            }
            "accuracy_min_scatter" => {
                accuracy_min_scatter = Some(number("accuracy_min_scatter", value)?);
            }
            "accuracy_max_scatter" => {
                accuracy_max_scatter = Some(number("accuracy_max_scatter", value)?);
            }
            "grenade_max_bounce" => {
                grenade_max_bounce = Some(integer("grenade_max_bounce", value)?);
            }
            "grenade_throw_factor1" => {
                grenade_throw_factor1 = Some(number("grenade_throw_factor1", value)?);
            }
            "grenade_throw_factor2" => {
                grenade_throw_factor2 = Some(number("grenade_throw_factor2", value)?);
            }
            "grenade_throw_factor3" => {
                grenade_throw_factor3 = Some(number("grenade_throw_factor3", value)?);
            }
            "grenade_throw_factor4" => {
                grenade_throw_factor4 = Some(number("grenade_throw_factor4", value)?);
            }
            "grenade_accuracy_factor" => {
                grenade_accuracy_factor = Some(number("grenade_accuracy_factor", value)?);
            }
            "grenade_distance_factor" => {
                grenade_distance_factor = Some(number("grenade_distance_factor", value)?);
            }
            "explosion_damage_base" => {
                explosion_damage_base = Some(number("explosion_damage_base", value)?);
            }
            // Recognized so a data overlay CAN override it; absent from the shipped file, which is
            // why it is the one key that falls back to a recovered image default rather than to
            // `MissingKey`.
            "damage_fall_off_factor" => {
                damage_fall_off_factor = Some(number("damage_fall_off_factor", value)?);
            }
            // ⭐ Кровь: гейт декали смерти (`sub_546CC0`). Шипнутая строка `blood 1`.
            "blood" => blood = Some(number("blood", value)?),
            _ => unrecognized.push(name.clone()),
        }
    }

    let inv = UnitInv {
        hex_cost_factor1: require(hex_cost_factor1, "hex_cost_factor1")?,
        hex_cost_factor2: require(hex_cost_factor2, "hex_cost_factor2")?,
        hex_cost_factor3: require(hex_cost_factor3, "hex_cost_factor3")?,
        hex_cost_run_factor: require(hex_cost_run_factor, "hex_cost_run_factor")?,
        hex_cost_crouch_factor: require(hex_cost_crouch_factor, "hex_cost_crouch_factor")?,
        turn_angle_for_1mp: require(turn_angle_for_1mp, "turn_angle_for_1mp")?,
        mps_for_pose_change: require(mps_for_pose_change, "mps_for_pose_change")?,
        max_weight_factor: require(max_weight_factor, "max_weight_factor")?,
        mps_for_turn_strength_factor: require(
            mps_for_turn_strength_factor,
            "mps_for_turn_strength_factor",
        )?,
        mps_for_turn_weight_factor: require(
            mps_for_turn_weight_factor,
            "mps_for_turn_weight_factor",
        )?,
        movepoints_for_use: require(movepoints_for_use, "movepoints_for_use")?,
        // KDR-144: recognized so a data overlay CAN override them; absent from the shipped file,
        // which is why they fall back to the original's own BSS zeroes (see the field docs)
        // rather than to `MissingKey`.
        movepoints_for_shipment: movepoints_for_shipment.unwrap_or(MOVEPOINTS_FOR_SHIPMENT_DEFAULT),
        movepoints_for_landing: movepoints_for_landing.unwrap_or(MOVEPOINTS_FOR_LANDING_DEFAULT),
        accuracy_common_factor: require(accuracy_common_factor, "accuracy_common_factor")?,
        accuracy_unit_factor: require(accuracy_unit_factor, "accuracy_unit_factor")?,
        accuracy_ammo_factor: require(accuracy_ammo_factor, "accuracy_ammo_factor")?,
        accuracy_distance_factor: require(accuracy_distance_factor, "accuracy_distance_factor")?,
        accuracy_distance_power: require(accuracy_distance_power, "accuracy_distance_power")?,
        accuracy_weapon_value: require(accuracy_weapon_value, "accuracy_weapon_value")?,
        accuracy_weapon_factor: require(accuracy_weapon_factor, "accuracy_weapon_factor")?,
        accuracy_sit_factor: require(accuracy_sit_factor, "accuracy_sit_factor")?,
        snapshot_accuracy_factor: require(snapshot_accuracy_factor, "snapshot_accuracy_factor")?,
        autoshot_accuracy_factor: require(autoshot_accuracy_factor, "autoshot_accuracy_factor")?,
        accuracy_fall_factor: require(accuracy_fall_factor, "accuracy_fall_factor")?,
        accuracy_min_scatter: require(accuracy_min_scatter, "accuracy_min_scatter")?,
        accuracy_max_scatter: require(accuracy_max_scatter, "accuracy_max_scatter")?,
        grenade_max_bounce: require(grenade_max_bounce, "grenade_max_bounce")?,
        grenade_throw_factor1: require(grenade_throw_factor1, "grenade_throw_factor1")?,
        grenade_throw_factor2: require(grenade_throw_factor2, "grenade_throw_factor2")?,
        grenade_throw_factor3: require(grenade_throw_factor3, "grenade_throw_factor3")?,
        grenade_throw_factor4: require(grenade_throw_factor4, "grenade_throw_factor4")?,
        grenade_accuracy_factor: require(grenade_accuracy_factor, "grenade_accuracy_factor")?,
        grenade_distance_factor: require(grenade_distance_factor, "grenade_distance_factor")?,
        explosion_damage_base: require(explosion_damage_base, "explosion_damage_base")?,
        damage_fall_off_factor: damage_fall_off_factor.unwrap_or(DAMAGE_FALL_OFF_FACTOR_DEFAULT),
        blood: require(blood, "blood")?,
    };
    Ok(UnitInvLoad { inv, unrecognized })
}

fn require<T>(value: Option<T>, key: &'static str) -> Result<T, UnitInvError> {
    value.ok_or(UnitInvError::MissingKey { key })
}

fn number(key: &'static str, value: &str) -> Result<f32, UnitInvError> {
    value.parse().map_err(|_| UnitInvError::NotANumber {
        key,
        value: value.to_owned(),
    })
}

fn integer(key: &'static str, value: &str) -> Result<i32, UnitInvError> {
    value.parse().map_err(|_| UnitInvError::NotANumber {
        key,
        value: value.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The real shipped file's own 39 non-blank rows, in the real file's own order and with the
    /// real file's own values (measured directly against
    /// `Scripts/pol/unit_inv.txt`), plus the file's own trailing blank line — a synthetic fixture
    /// (not the real file, so this test does not need disk access) but byte-for-byte the same
    /// `name\tvalue` pairs the shipped file carries, so this doubles as this module's own record of
    /// the full 39-row shape.
    const FIXTURE: &str = "\
dexterity_max\t100\tcomment\r\n\
strength+dexterity_max\t190\tcomment\r\n\
strength+wisdom_max\t220\tcomment\r\n\
strength+accuracy_max\t190\tcomment\r\n\
accuracy+drive_max\t250\tcomment\r\n\
turn_angle_for_1mp\t90.0\tcomment\r\n\
mps_for_pose_change\t7\tcomment\r\n\
hex_cost_factor1\t10.0\r\n\
hex_cost_factor2\t1.2\tcomment\r\n\
hex_cost_factor3\t100.0\r\n\
hex_cost_run_factor\t1.31\tcomment\r\n\
hex_cost_crouch_factor\t2.0\tcomment\r\n\
max_weight_factor\t2.5\tcomment\r\n\
mps_for_turn_strength_factor\t1.5\tcomment\r\n\
mps_for_turn_weight_factor\t1.1\r\n\
accuracy_distance_factor\t1.0\tcomment\r\n\
accuracy_common_factor\t1.0\r\n\
accuracy_unit_factor\t1.2\r\n\
accuracy_ammo_factor\t1.0\r\n\
accuracy_distance_power\t1.1\r\n\
accuracy_weapon_value\t1.01\r\n\
accuracy_weapon_factor\t100.0\r\n\
accuracy_sit_factor\t0.25\tcomment\r\n\
snapshot_accuracy_factor\t2.0\tcomment\r\n\
autoshot_accuracy_factor\t2.5\tcomment\r\n\
accuracy_fall_factor\t1\tcomment\r\n\
grenade_max_bounce\t1\tcomment\r\n\
grenade_throw_factor1\t7\tcomment\r\n\
grenade_throw_factor2\t0.07\r\n\
grenade_throw_factor3\t10\r\n\
grenade_throw_factor4\t10\r\n\
grenade_accuracy_factor\t90\tcomment\r\n\
grenade_distance_factor\t3.3\tcomment\r\n\
accuracy_min_scatter\t0.3\r\n\
accuracy_max_scatter\t0.6\r\n\
movepoints_for_use\t3\r\n\
explosion_damage_base\t70\r\n\
blood\t1\r\n\
all_visible_when_moves_unlimited\t1\r\n\
\r\n";

    fn fixture_load() -> UnitInvLoad {
        build(&parse_rows(FIXTURE.as_bytes()).expect("parse")).expect("build")
    }

    #[test]
    fn all_eleven_movement_keys_read_the_documented_values() {
        let load = fixture_load();
        assert_eq!(load.inv.hex_cost_factor1, 10.0);
        assert_eq!(load.inv.hex_cost_factor2, 1.2);
        assert_eq!(load.inv.hex_cost_factor3, 100.0);
        assert_eq!(load.inv.hex_cost_run_factor, 1.31);
        assert_eq!(load.inv.hex_cost_crouch_factor, 2.0);
        assert_eq!(load.inv.turn_angle_for_1mp, 90.0);
        assert_eq!(load.inv.mps_for_pose_change, 7);
        assert_eq!(load.inv.max_weight_factor, 2.5);
        assert_eq!(load.inv.mps_for_turn_strength_factor, 1.5);
        assert_eq!(load.inv.mps_for_turn_weight_factor, 1.1);
        assert_eq!(load.inv.movepoints_for_use, 3);
    }

    /// The M6 addition: the 21 accuracy/grenade/explosion combat-math keys, proven raw (no
    /// transform) by the module doc's exhaustive disassembly grep — see the module doc for the
    /// evidence. `grenade_max_bounce` is the one `i32` here; every other key is `f32`, including the
    /// four the shipped file spells without a decimal point.
    #[test]
    fn all_twenty_one_combat_math_keys_read_the_documented_values() {
        let load = fixture_load();
        assert_eq!(load.inv.accuracy_common_factor, 1.0);
        assert_eq!(load.inv.accuracy_unit_factor, 1.2);
        assert_eq!(load.inv.accuracy_ammo_factor, 1.0);
        assert_eq!(load.inv.accuracy_distance_factor, 1.0);
        assert_eq!(load.inv.accuracy_distance_power, 1.1);
        assert_eq!(load.inv.accuracy_weapon_value, 1.01);
        assert_eq!(load.inv.accuracy_weapon_factor, 100.0);
        assert_eq!(load.inv.accuracy_sit_factor, 0.25);
        assert_eq!(load.inv.snapshot_accuracy_factor, 2.0);
        assert_eq!(load.inv.autoshot_accuracy_factor, 2.5);
        assert_eq!(load.inv.accuracy_fall_factor, 1.0);
        assert_eq!(load.inv.accuracy_min_scatter, 0.3);
        assert_eq!(load.inv.accuracy_max_scatter, 0.6);
        assert_eq!(load.inv.grenade_max_bounce, 1);
        assert_eq!(load.inv.grenade_throw_factor1, 7.0);
        assert_eq!(load.inv.grenade_throw_factor2, 0.07);
        assert_eq!(load.inv.grenade_throw_factor3, 10.0);
        assert_eq!(load.inv.grenade_throw_factor4, 10.0);
        assert_eq!(load.inv.grenade_accuracy_factor, 90.0);
        assert_eq!(load.inv.grenade_distance_factor, 3.3);
        assert_eq!(load.inv.explosion_damage_base, 70.0);
    }

    /// The one key with a recovered image default: absent from the shipped 39 rows, so a load of
    /// the real file must still produce `10.0` and must NOT fail.
    #[test]
    fn damage_fall_off_factor_defaults_to_the_images_own_ten() {
        let load = fixture_load();
        assert_eq!(load.inv.damage_fall_off_factor, 10.0);
        assert_eq!(
            load.inv.damage_fall_off_factor,
            DAMAGE_FALL_OFF_FACTOR_DEFAULT
        );
        // ...and a data overlay that DOES ship the row wins over the default.
        let mut rows = parse_rows(FIXTURE.as_bytes()).expect("parse");
        rows.push(("damage_fall_off_factor".to_owned(), "4.5".to_owned()));
        assert_eq!(build(&rows).expect("build").inv.damage_fall_off_factor, 4.5);
    }

    #[test]
    fn turn_threshold_radians_halves_ninety_degrees_to_pi_over_four() {
        let load = fixture_load();
        let threshold = load.inv.turn_threshold_radians();
        assert!(
            (threshold - std::f32::consts::FRAC_PI_4).abs() < 1e-6,
            "90.0 * (pi/360) must be pi/4 (45 degrees), got {threshold}"
        );
        // The mix-up this exists to catch: pi/180 would give pi/2 (90 degrees) instead.
        assert!(
            (threshold - std::f32::consts::FRAC_PI_2).abs() > 1e-3,
            "threshold must NOT equal pi/180's result (pi/2)"
        );
    }

    // -- KDR-144: цены посадки/высадки (`dword_703F4C`/`dword_703F50`) ----------------------

    /// ⛔ КРАСНЕЕТ на реализации, где отсутствие ключа — `MissingKey`: у оригинала оба глобала
    /// живут в BSS, и лоадер на шипнутых данных их просто не пишет — игра работает с нулями,
    /// посадка/высадка бесплатны (`docs/audit/2026-09-09-kdr-vehicle-driving-and-mp.md` §1).
    #[test]
    fn the_shipment_and_landing_prices_default_to_zero_when_the_rows_are_absent() {
        // Фикстура — точная копия шипнутого файла: обоих ключей в нём нет.
        let load = fixture_load();
        assert_eq!(
            load.inv.movepoints_for_shipment,
            MOVEPOINTS_FOR_SHIPMENT_DEFAULT
        );
        assert_eq!(
            load.inv.movepoints_for_landing,
            MOVEPOINTS_FOR_LANDING_DEFAULT
        );
        assert_eq!(load.inv.movepoints_for_shipment, 0);
        assert_eq!(load.inv.movepoints_for_landing, 0);
    }

    /// ⛔ КРАСНЕЕТ на реализации, где ключ не читается вовсе (диагностика «ключа нет в данных
    /// КДР» должна разрешаться ОВЕРЛЕЮ данных, а не игнором в коде): строка в файле обязана
    /// доехать до поля.
    #[test]
    fn the_shipment_and_landing_rows_are_read_when_an_overlay_ships_them() {
        let mut rows = parse_rows(FIXTURE.as_bytes()).expect("parse");
        rows.push(("movepoints_for_shipment".to_owned(), "5".to_owned()));
        rows.push(("movepoints_for_landing".to_owned(), "4".to_owned()));
        let load = build(&rows).expect("build");
        assert_eq!(load.inv.movepoints_for_shipment, 5);
        assert_eq!(load.inv.movepoints_for_landing, 4);
    }

    #[test]
    fn a_row_outside_the_known_thirty_two_is_diagnosed_not_dropped_silently() {
        let load = fixture_load();
        assert_eq!(
            load.unrecognized,
            [
                "dexterity_max",
                "strength+dexterity_max",
                "strength+wisdom_max",
                "strength+accuracy_max",
                "accuracy+drive_max",
                "all_visible_when_moves_unlimited",
            ]
        );
    }

    /// ⭐ Кровь: ключ `blood` теперь ТИПИЗОВАН (гейт декали смерти `sub_546CC0`), и шипнутое
    /// значение `1` доезжает до поля. Оверлей данных при этом может его перекрыть.
    #[test]
    fn the_blood_flag_reads_the_shipped_one_and_takes_an_overlay() {
        let load = fixture_load();
        assert_eq!(load.inv.blood, 1.0);
        let mut rows = parse_rows(FIXTURE.as_bytes()).expect("parse");
        rows.push(("blood".to_owned(), "0".to_owned()));
        assert_eq!(build(&rows).expect("build").inv.blood, 0.0);
    }

    #[test]
    fn a_missing_required_key_is_a_hard_error() {
        let rows = parse_rows(b"hex_cost_factor1\t10.0\r\n").expect("parse");
        let error = build(&rows).unwrap_err();
        assert_eq!(
            error,
            UnitInvError::MissingKey {
                key: "hex_cost_factor2"
            }
        );
    }

    #[test]
    fn a_line_with_no_value_column_is_malformed() {
        let error = parse_rows(b"hex_cost_factor1\r\n").unwrap_err();
        assert_eq!(
            error,
            UnitInvError::MalformedLine {
                line: 1,
                text: "hex_cost_factor1".to_owned()
            }
        );
    }

    #[test]
    fn a_non_numeric_value_is_reported_by_key_and_value() {
        let rows = vec![("hex_cost_factor1".to_owned(), "not_a_number".to_owned())];
        let error = build(&rows).unwrap_err();
        assert_eq!(
            error,
            UnitInvError::NotANumber {
                key: "hex_cost_factor1",
                value: "not_a_number".to_owned()
            }
        );
    }

    #[test]
    fn blank_lines_including_a_trailing_one_are_not_rows() {
        let rows = parse_rows(FIXTURE.as_bytes()).expect("parse");
        // 39 data rows in the fixture above (the real shipped file's own full row count); the
        // trailing blank line contributes nothing.
        assert_eq!(rows.len(), 39);
    }
}
