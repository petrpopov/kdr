//! M8 / block 7 — the trading ECONOMY: what a trader stocks, what a thing is worth, and who is
//! not allowed to stand behind the counter any more.
//!
//! Recon: `docs/audit/m8/recon-trade.md`. **The trading SCREEN is not here** — the widget pass is a
//! separate block, and this module deliberately stops at the arithmetic and the data.
//!
//! # The one formula the whole block hangs off
//!
//! ```text
//! price = max( trunc( Thing::GetCost() * K ), 1 )
//! ```
//!
//! `K` is one number out of one cell of `Scripts/Logic/traders.txt`, at the crossing of
//! "row = item" and "column = trader". That cell is `"f1;f2;f3;f4"`:
//!
//! | field | meaning | where it is proved |
//! |---|---|---|
//! | 1 | multiplier the PLAYER BUYS at | `sub_57D490` @`0x57D4C7`: `mulss xmm0,[esi+0x20]` |
//! | 2 | multiplier the PLAYER SELLS at | `sub_57D420` @`0x57D457`: `mulss xmm0,[esi+0x1c]` |
//! | 3 | probability the item is in stock at all | `sub_549F40`: `if (rand01() > f3) -> 0` |
//! | 4 | `min-max` of how many | `count = min + randInt(max - min)`, i.e. `[min, max - 1]` |
//!
//! An item MISSING from the trader's column is not "not for sale": buying it falls through at
//! `×1.0` (no multiply at all, `0x57D4D9..0x57D4E8`) and selling it at `×0.7`
//! (`0x57D471 mulss xmm0,[0x684b14]`, and `[0x684B14]` really is `33 33 33 3f` in the shipped PE).
//! Both are held by golden tables taken by EXECUTING those bytes — see
//! `crates/kdgame/oracle/EMULATOR-ORACLE.md` and `crates/kdgame/tests/oracle_m8_trade.rs`.
//!
//! **Every rounding in the chain is a truncation toward zero** (`cvttss2si`), never a round; the
//! only clamp is the `max(p, 1)` in the tails of `sub_57D790`/`sub_57D4F0`.
//!
//! # Four things this module is NOT, each of them a project belief that did not survive recon
//!
//! * **There is no damaged-item price.** Not one wear/condition/health multiplier exists anywhere
//!   in `Thing::GetCost -> ×K -> trunc -> max(1)`; all three `GetCost` implementations are quoted
//!   in [`cost`] and none reads a condition.
//! * **There is no skill, charisma or barter effect on price.** The only character-dependent gate
//!   is [`rank_allows`], and it FORBIDS a purchase rather than repricing it.
//! * **The trader's `name`/`description` rows of `traders.txt` are dead data.** `sub_57D900` files
//!   them under category `0`, which its `switch` does not handle. The text the game shows comes
//!   from `Scripts/pol/locale2.txt` under `traders.<sys_name>.name` / `.description` — the same
//!   overlay [`super::items::ItemTables::localize`] already uses.
//! * **Restocking does not exist.** The factory runs exactly once, from `TraderXlsSpawner`
//!   (`sub_54D270`) as the trader's body is seated. No timer, no "a day passed" event, no second
//!   call anywhere in the image — which is why [`assortment`] is called from
//!   [`super::spawn_runtime::populate_into_with_difficulty`] and from nowhere else.
//!
//! # What is wired, and what is honestly not
//!
//! Two things run in the live game today, both inside
//! [`super::spawn_runtime::populate_into_with_difficulty`]: [`assortment`] (every trader body that
//! is seated gets its stock rolled) and [`DeadTraders::blocks`] (the spawn veto). Everything else
//! here — [`buy_price`], [`sell_price`], [`buy`], [`sell_all`], [`rank_allows`], [`Purse`] — has no
//! caller, because the only caller the original has is the trading screen and this port has no
//! screens. That debt is declared in `crates/kdgame/oracle/UNWIRED_WAIVERS.md`, dated, rather than
//! left silent.
//!
//! [`DeadTraders`] is wired the way `killed` already is in
//! [`super::spawn_runtime::difficulty_respawner_adjust`]: the set is REAL and exercised, and the
//! call site passes an empty one, because the port has no level-state persistence to carry a name
//! across a map change yet. Wiring the source later is a change of ARGUMENT, not of logic.

use serde::{Deserialize, Serialize};

use super::carried::Carried;
use super::items::ItemTables;
use super::locale2::Locale2;
use super::rng::Lehmer;
use super::spawn::{Section, SpawnEntry};
use super::table::{Table, TableError};
use super::tables::{load_logic_table, LogicError};
use crate::shell::Assets;
use std::collections::{BTreeMap, BTreeSet};

/// `cvttss2si`: truncate toward zero, and answer the "integer indefinite" `i32::MIN` for anything
/// the destination cannot hold (including NaN).
///
/// Rust's `as` SATURATES instead, which is a different function on exactly the inputs the golden
/// tables of this block probe (`ammo_cost.tsv` divides by `basic_quality`, so a zero there produces
/// an infinity that has to land on `0x80000000` and not on `i32::MAX`).
/// [`super::hack`] carries the same helper for the same reason; it is private there.
#[must_use]
fn truncate_to_i32(value: f32) -> i32 {
    if (-2_147_483_648.0..2_147_483_648.0).contains(&value) {
        value as i32
    } else {
        i32::MIN
    }
}

/// The ten item categories a trader column is divided into — `ThingInfo::kind` (`sub_4FB390`,
/// `*(info + 20)`), which is what `sub_57D330` files a parsed cell under and what
/// `sub_57D490`/`sub_57D420` look a price up by.
///
/// The numbers are the original's own, read straight out of `sub_57D330`'s switch
/// (`0x57D330`): the section keyword `sub_57D580` returns `5..=14` for is mapped to a bit.
///
/// ⚠️ These masks live in the THING-kind namespace. The `1024` in
/// [`DeadTraders::blocks`] is a different namespace (spawn-record kind) that happens to use the
/// same number; conflating them would make a scanner un-spawnable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TradeCategory {
    /// `weapons`, `sub_57D580` code 5, mask `1`.
    Weapons,
    /// `ammunition`, code 6, mask `2`.
    Ammunition,
    /// `grenades`, code 7, mask `4`.
    Grenades,
    /// `implant`, code 13, mask `8`.
    Implant,
    /// `armour`, code 8, mask `16`.
    Armour,
    /// `medikit`, code 9, mask `32`.
    Medikit,
    /// `keys`, code 14, mask `128`. **No shipped trader column has this section** — the reader
    /// knows it, the data never uses it.
    Keys,
    /// `camera`, code 11, mask `256`.
    Camera,
    /// `shield`, code 12, mask `512`.
    Shield,
    /// `scanner`, code 10, mask `1024`.
    Scanner,
}

impl TradeCategory {
    /// `sub_57D330`'s own bit for this section (`0x57D330`, the switch on `sub_57D580`'s code).
    #[must_use]
    pub const fn kind_mask(self) -> i32 {
        match self {
            TradeCategory::Weapons => 1,
            TradeCategory::Ammunition => 2,
            TradeCategory::Grenades => 4,
            TradeCategory::Implant => 8,
            TradeCategory::Armour => 16,
            TradeCategory::Medikit => 32,
            TradeCategory::Keys => 128,
            TradeCategory::Camera => 256,
            TradeCategory::Shield => 512,
            TradeCategory::Scanner => 1024,
        }
    }

    /// The property-row name that opens this section in `traders.txt`, as `sub_57D580` (`0x57D580`)
    /// spells it. Note `armour`, not `armor` — the trader table disagrees with the item table's own
    /// file name, and a reader that "corrected" it would find no armour section at all.
    #[must_use]
    pub const fn section_row(self) -> &'static str {
        match self {
            TradeCategory::Weapons => "weapons",
            TradeCategory::Ammunition => "ammunition",
            TradeCategory::Grenades => "grenades",
            TradeCategory::Implant => "implant",
            TradeCategory::Armour => "armour",
            TradeCategory::Medikit => "medikit",
            TradeCategory::Keys => "keys",
            TradeCategory::Camera => "camera",
            TradeCategory::Shield => "shield",
            TradeCategory::Scanner => "scanner",
        }
    }

    /// Which category a runtime item belongs to — the port's stand-in for `ThingInfo::kind`
    /// (`sub_4FB390`, `0x4FB390`, a plain `*(info + 20)`), which is what `sub_57D490`/`sub_57D420`
    /// look a price up by. Here it is the [`Carried`] variant the item was built as, because that
    /// variant IS the factory slot the original built it from.
    ///
    /// `None` for the two variants no trade section can hold: [`Carried::Money`] (money is not
    /// merchandise) and [`Carried::Info`] (an encyclopedia record, not a thing).
    #[must_use]
    pub const fn of_carried(item: &Carried) -> Option<TradeCategory> {
        match item {
            Carried::Weapon { .. } => Some(TradeCategory::Weapons),
            Carried::Ammo { .. } => Some(TradeCategory::Ammunition),
            Carried::Grenade(_) => Some(TradeCategory::Grenades),
            Carried::Implant(_) => Some(TradeCategory::Implant),
            Carried::Armor(_) => Some(TradeCategory::Armour),
            Carried::Medikit { .. } => Some(TradeCategory::Medikit),
            Carried::Key(_) => Some(TradeCategory::Keys),
            Carried::Camera(_) => Some(TradeCategory::Camera),
            Carried::Shield(_) => Some(TradeCategory::Shield),
            Carried::Scanner(_) => Some(TradeCategory::Scanner),
            Carried::Money(_) | Carried::Info { .. } => None,
        }
    }

    /// **The order `sub_54A260` (`0x54A260`) walks the sections in when it fills a trader.**
    ///
    /// This is not the file's row order and not any tidy grouping: it is the literal order of the
    /// ten `sub_548730(...)` calls at `0x54A260`, identified by the section string each predicate
    /// compares (`sub_54A530` = `ammunition`, `sub_54A580` = `armour`, `sub_54AE20` = `weapons`,
    /// `sub_54A860` = `medikit`, `sub_54A7C0` = `implant`, `sub_54A900` = `shield`,
    /// `sub_54A5D0` = `camera`, `sub_54A8B0` = `scanner`, `sub_54A620` = `grenades`,
    /// `sub_54A810` = `keys`).
    ///
    /// ⚠️ The recon report guessed `weapons, ammunition, grenades, armour, medikit, scanner,
    /// camera, shield, implant, keys`; the image says otherwise, and the order is load-bearing
    /// because every section consumes draws off the shared [`Lehmer`] stream.
    pub const ASSORTMENT_ORDER: [TradeCategory; 10] = [
        TradeCategory::Ammunition,
        TradeCategory::Armour,
        TradeCategory::Weapons,
        TradeCategory::Medikit,
        TradeCategory::Implant,
        TradeCategory::Shield,
        TradeCategory::Camera,
        TradeCategory::Scanner,
        TradeCategory::Grenades,
        TradeCategory::Keys,
    ];

    /// Whether a `traders.txt` property row opens a section — `sub_54A670` (`0x54A670`), which is
    /// what stops [`assortment`]'s per-section walk. Ten names, exactly [`Self::ASSORTMENT_ORDER`]'s
    /// (`sub_54A670` spells `weapons`/`ammunition` inline and delegates the other eight).
    #[must_use]
    fn is_section_row(name: &str) -> bool {
        TradeCategory::ASSORTMENT_ORDER
            .iter()
            .any(|category| category.section_row() == name)
    }
}

/// The two multipliers one `traders.txt` cell yields — `sub_57D830` (`0x57D830`) parses them and
/// `sub_57D330` (`0x57D330`) stores them in the trader's per-category map.
///
/// Field 1 of the cell is [`Self::buy`] and field 2 is [`Self::sell`], from the player's point of
/// view: the shipped text agrees independently — `traders.toru.description` in
/// `Scripts/pol/locale2.txt` reads «Оружие: Продажа - 1.0 / Покупка - 0.5» and `toru`'s weapon
/// cells are all `"1;0.5;0"`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TradeFactors {
    /// Field 1: what the trader SELLS at, i.e. what the player pays. `sub_57D490` reads it from
    /// `[esi+0x20]`.
    pub buy: f32,
    /// Field 2: what the trader BUYS at, i.e. what the player receives. `sub_57D420` reads it from
    /// `[esi+0x1c]`.
    pub sell: f32,
}

/// One trader column of `traders.txt`, as `sub_57D900` (`0x57D900`, `TraderInfoReader`) reads it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TraderInfo {
    /// The column header — the name a `Scripts/Spawn/<level>.txt` `traders` row refers to.
    pub sys_name: String,
    /// `traders.<sys_name>.name` out of `Scripts/pol/locale2.txt`, NOT the table's `name` row:
    /// `sub_57D900` builds exactly that key (`"traders." + sys_name + ".name"`) and the table's own
    /// row is never read. Empty when the overlay has no key, with no fallback — the same rule
    /// [`super::items::ItemTables::localize`] follows.
    pub name: String,
    /// `traders.<sys_name>.description`, same rule.
    pub description: String,
    /// `skin` row (`sub_57D580` code 1) — `TraderInfo+56`.
    pub skin: String,
    /// `animations` row (code 2) — `TraderInfo+68`.
    pub animations: String,
    /// `TraderInfo+80`, the byte `BuyPrice`/`SellPrice` refuse on when it is `0`.
    ///
    /// `sub_57D900` writes a literal `1` before its loop and only the `trade_for` row (code 16)
    /// can lower it, and only when that row's cell is exactly the word `rank` (see
    /// [`read_rank_flag`]). **No shipped column has a `trade_for` row**, so all 15 traders trade.
    pub trades: bool,
    /// Every property row of the column, in file order, as `(row name, raw cell)` — the shape both
    /// `sub_57D900` and `sub_548730` walk. Kept raw because the two walks read the SAME cell text
    /// differently: the price parse takes two floats out of it (`sub_57D830`), the stock roll takes
    /// three floats and a range (`sub_549F40`).
    pub rows: Vec<(String, String)>,
    /// `TraderInfo+84`: the per-category price map, keyed by
    /// `(`[`TradeCategory::kind_mask`]`, item sys_name)`. Only rows whose cell parsed as two
    /// numbers are here — a bare `"0"` cell yields no entry at all, which is what makes it mean
    /// "not stocked", not "free".
    factors: BTreeMap<(i32, String), TradeFactors>,
}

impl TraderInfo {
    /// The pair for one item, or `None` when this trader's column has no usable cell for it —
    /// the map miss both `sub_57D490` and `sub_57D420` branch on.
    #[must_use]
    pub fn factors(&self, category: TradeCategory, sys_name: &str) -> Option<&TradeFactors> {
        self.factors
            .get(&(category.kind_mask(), sys_name.to_owned()))
    }

    /// Rows of one section, in file order — `sub_548730` (`0x548730`): find the row that opens the
    /// section, then take every row after it until an EMPTY row name or the next section row.
    ///
    /// An absent section (no shipped column has `keys`) yields nothing, exactly as the original
    /// does: its header scan runs off the end and the seating loop never starts.
    #[must_use]
    pub fn section(&self, category: TradeCategory) -> &[(String, String)] {
        let Some(header) = self
            .rows
            .iter()
            .position(|(name, _)| name == category.section_row())
        else {
            return &[];
        };
        let body = &self.rows[header + 1..];
        let end = body
            .iter()
            .position(|(name, _)| name.is_empty() || TradeCategory::is_section_row(name))
            .unwrap_or(body.len());
        &body[..end]
    }
}

/// Every trader column of `Scripts/Logic/traders.txt`, keyed by the column header — the set
/// `TraderInfoReader` (`sub_57D900`, `0x57D900`) fills one [`TraderInfo`] of at a time.
///
/// The file is TRANSPOSED — property names run down its first column and each trader is a column —
/// so it is read through [`Table::parse_transposed`], which [`super::tables::TRANSPOSED`] already
/// routes it to.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TraderTable {
    pub traders: BTreeMap<String, TraderInfo>,
}

impl TraderTable {
    /// ≙ `sub_57D900` (`0x57D900`) run once per column: read every trader out of an already-parsed
    /// transposed table and lay the localized display text over it.
    #[must_use]
    pub fn from_table(table: &Table, locale2: &Locale2) -> TraderTable {
        let mut traders = BTreeMap::new();
        for row in table.rows() {
            let sys_name = row.get("sys_name").unwrap_or_default().trim().to_owned();
            if sys_name.is_empty() {
                continue;
            }
            let mut info = TraderInfo {
                name: locale2.field_owned("traders", &sys_name, "name"),
                description: locale2.field_owned("traders", &sys_name, "description"),
                // `sub_57D900` stores a literal 1 before the property loop; only a `trade_for`
                // row can change it, and no shipped column has one.
                trades: true,
                sys_name: sys_name.clone(),
                ..TraderInfo::default()
            };
            // `sub_57D900` iterates properties from index 1: index 0 is the `sys_name` row, whose
            // value is the column header this trader is keyed by.
            let mut category: Option<TradeCategory> = None;
            for index in 1..table.columns().len() {
                let property = table.columns()[index].trim();
                let cell = row.field(index).unwrap_or_default().trim();
                info.rows.push((property.to_owned(), cell.to_owned()));
                match section_key(property) {
                    // Code 1 / 2: the two model references.
                    SectionKey::Skin => info.skin = cell.to_owned(),
                    SectionKey::Animations => info.animations = cell.to_owned(),
                    // Codes 5..=14: from here on, item rows belong to this category.
                    SectionKey::Section(next) => category = Some(next),
                    // Code 16: `sub_46E370(cell, "rank")`. Unreachable on shipped data.
                    SectionKey::TradeFor => info.trades = read_rank_flag(cell),
                    // Code 15: an item row. Rows before the first section header (`name`,
                    // `description`) land here with no category and are dropped — `sub_57D330`'s
                    // switch has no case for category 0, which is why the table's own `name` row
                    // is dead data.
                    SectionKey::Item => {
                        if let (Some(category), Some(factors)) = (category, parse_cell(cell)) {
                            info.factors
                                .insert((category.kind_mask(), property.to_owned()), factors);
                        }
                    }
                    // Codes 3 / 4: `sys_name` and `properties` -- the switch ignores both.
                    SectionKey::Ignored => {}
                }
            }
            traders.insert(sys_name, info);
        }
        TraderTable { traders }
    }

    /// Read `Scripts/Logic/traders.txt` through the asset overlays, with `Scripts/pol/locale2.txt`
    /// laid over the display text — the pair `sub_57D900` reads together.
    ///
    /// # Errors
    /// Whatever [`load_logic_table`] rejects.
    pub fn load(assets: &Assets) -> Result<TraderTable, LogicError> {
        let table = load_logic_table(assets, "traders")?;
        Ok(TraderTable::from_table(
            &table,
            &Locale2::load_or_empty(assets),
        ))
    }

    /// The same over raw CP1251 bytes, for tests and tools.
    ///
    /// # Errors
    /// Whatever [`Table::parse_transposed`] rejects.
    pub fn parse(name: &str, bytes: &[u8], locale2: &Locale2) -> Result<TraderTable, TableError> {
        Ok(TraderTable::from_table(
            &Table::parse_transposed(name, bytes)?,
            locale2,
        ))
    }

    #[must_use]
    pub fn get(&self, sys_name: &str) -> Option<&TraderInfo> {
        self.traders.get(sys_name)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.traders.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.traders.is_empty()
    }
}

/// What `sub_57D580` (`0x57D580`) answers for one property-row name, as the shape the caller's
/// switch actually cares about rather than as the raw integer.
enum SectionKey {
    /// Code 1.
    Skin,
    /// Code 2.
    Animations,
    /// Codes 5..=14 — the ten section headers.
    Section(TradeCategory),
    /// Code 15 — anything else, i.e. an item row.
    Item,
    /// Code 16 — `trade_for`.
    TradeFor,
    /// Codes 3 (`sys_name`) and 4 (`properties`): the reader's switch has no case for either.
    Ignored,
}

/// ≙ `sub_57D580` (`0x57D580`), which is a chain of EXACT string compares in this order: `skin`,
/// `sys_name`, `animations`, then `properties`, `weapons`, `ammunition`, `grenades`, `armour`,
/// `medikit`, `scanner`, `camera`, `shield`, `implant`, `keys`, and finally `trade_for` (whose
/// compare result is added to 15, so a hit is 16 and a miss is 15).
fn section_key(name: &str) -> SectionKey {
    match name {
        "skin" => SectionKey::Skin,
        "animations" => SectionKey::Animations,
        "sys_name" | "properties" => SectionKey::Ignored,
        "trade_for" => SectionKey::TradeFor,
        other => match TradeCategory::ASSORTMENT_ORDER
            .iter()
            .find(|category| category.section_row() == other)
        {
            Some(&category) => SectionKey::Section(category),
            None => SectionKey::Item,
        },
    }
}

/// ≙ the `trade_for` arm of `sub_57D900`: `*(this + 80) = sub_46E370(cell, "rank")`.
///
/// `sub_46E370` (`0x46E370`) is `a != b`, written as an inequality of lengths first and a
/// `char_traits::compare` second — so the flag is `cell != "rank"`, and a `trade_for` row whose
/// cell is literally the word `rank` is what turns a trader OFF. Unreachable on shipped data: no
/// column carries a `trade_for` row at all, so all 15 traders keep the literal `1`
/// `sub_57D900` writes before its loop.
fn read_rank_flag(cell: &str) -> bool {
    cell != "rank"
}

/// ≙ `sub_57D830` (`0x57D830`): `istringstream(cell) >> buy >> ';' >> sell`, and the ENTRY IS ONLY
/// CREATED IF THE STREAM IS STILL `good()` afterwards.
///
/// That last clause is the whole meaning of a bare `"0"` cell: field 1 reads as `0`, the `;`
/// extraction hits end of input and sets `failbit`, the second float never reads, `good()` is
/// false, and `sub_57D330` stores nothing. A cell with exactly two fields (`"2;0.6"`) is dropped
/// for the same reason — reading the last number sets `eofbit`, and `good()` is false with it set.
/// No shipped cell has only two fields, so this only matters to a data overlay.
///
/// The `0.7f`/`1.0f` pair `sub_57D330` initializes the slots with (`0x57D33D`/`0x57D344`) is DEAD:
/// `sub_57D830` overwrites both with `-1.0f` unconditionally before parsing, and on a parse failure
/// no entry is written at all.
fn parse_cell(cell: &str) -> Option<TradeFactors> {
    let mut stream = Stream::new(cell);
    let buy = stream.f32()?;
    stream.separator();
    let sell = stream.f32()?;
    stream.good().then_some(TradeFactors { buy, sell })
}

/// How many of one item this trader has in stock — ≙ `sub_549F40` (`0x549F40`).
///
/// ```text
/// if cell == "0": return 0                       # exact string compare, no RNG drawn
/// stream >> f1 >> ';' >> f2 >> ';' >> f3 >> ';'
/// if rand01() > f3: return 0                     # sub_510BE0, ALWAYS drawn once
/// min = 1; max = 0
/// if stream.good():
///     stream >> min >> '-'
///     if stream.good(): stream >> max
///     if max - min < 0: return min
/// if max - min != 0: return min + randInt(max - min)     # sub_510C20 -> [0, n-1]
/// return min
/// ```
///
/// Three consequences worth spelling out, because each one is a place a plausible rewrite differs:
///
/// * **The upper bound is not reached.** `sub_510C20(n)` builds `{0, n - 1, n - 1}` on the stack,
///   so the draw is `[0, n - 1]` and the count is `[min, max - 1]`. `"1-2"` therefore always means
///   exactly one.
/// * **A cell with no range at all yields ONE**, not zero: `min` starts at `1` and `max` at `0`,
///   the `good()` test fails (reading `f3` at end of input set `eofbit`), and the fall-through
///   returns `min`.
/// * **The probability draw happens even when the probability is zero**, so a `"…;0"` row still
///   costs the shared RNG stream one real draw. The comparison is STRICT (`rand01() > f3`), and
///   this port's `rand01` is closed at `1.0` ([`Lehmer::next_f32`]'s own doc), so `f3 == 1` is
///   always in stock and `f3 == 0` is in stock only on an exact-zero draw.
///
/// ⚠️ One divergence, stated rather than hidden: the original reads all three floats into the SAME
/// stack slot, so a cell whose FIRST field fails to parse leaves that slot uninitialized and the
/// comparison reads stack garbage. This port starts the slot at `0.0`. The "value is unchanged when
/// extraction fails" behaviour of the later two reads IS reproduced (a `"2;0.6"` cell makes the
/// probability `0.6`, not zero), because that one is defined and reachable.
#[must_use]
pub fn stock_count(cell: &str, rng: &mut Lehmer) -> u32 {
    if cell == "0" {
        return 0;
    }
    let mut stream = Stream::new(cell);
    // One slot, three reads -- see the doc: a failed read leaves the previous value in place.
    let mut probability = 0.0_f32;
    for _ in 0..3 {
        if let Some(value) = stream.f32() {
            probability = value;
        }
        stream.separator();
    }
    if rng.next_f32() > probability {
        return 0;
    }
    let mut min = 1_i32;
    let mut max = 0_i32;
    // `v9` in the pseudocode, and the ONE place a careless transcription goes wrong: on the branch
    // where the range was read it is `max - min`, but on the branch where there IS no range it is
    // `max` itself, i.e. the untouched `0`. Writing `max - min` for both makes a rangeless cell ask
    // for a draw below `-1`, which as an unsigned range never terminates.
    let span;
    if stream.good() {
        if let Some(value) = stream.i32() {
            min = value;
        }
        stream.separator();
        if stream.good() {
            if let Some(value) = stream.i32() {
                max = value;
            }
        }
        span = max - min;
        if span < 0 {
            return min.max(0) as u32;
        }
    } else {
        span = max;
    }
    if span != 0 {
        // `min` cannot be negative here without `span` having been negative first, but the cast is
        // guarded anyway: a wrapped count would seat billions of items.
        return (min + rng.next_below(span as u32) as i32).max(0) as u32;
    }
    min.max(0) as u32
}

/// One line of a trader's stock: an item name, the section it came out of, and how many of it
/// [`stock_count`] rolled.
///
/// The original creates `count` SEPARATE `Thing` objects here (`sub_548730`'s inner `do/while`);
/// this keeps the multiplicity as a number because nothing downstream can tell the copies apart —
/// every one of them is built from the same row with the same default fill (a full ammunition
/// pack, an empty weapon; see [`assortment`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StockEntry {
    pub category: TradeCategory,
    pub sys_name: String,
    pub count: u32,
}

/// Roll a trader's whole assortment — ≙ `sub_54A260` (`0x54A260`) over `sub_548730` (`0x548730`).
///
/// Ten sections in [`TradeCategory::ASSORTMENT_ORDER`], each walked in file order, each row costing
/// [`stock_count`] its draws off `rng`. Rows that rolled zero are dropped rather than kept with a
/// count of `0`, because the original creates no object for them.
///
/// **What the created things look like, and why this carries only names.** The ten factories
/// (`sub_549970`, `sub_549990`, …) all build an EMPTY item: ammunition with count `0`, which
/// `sub_5348D0` then fills to `basic_quality` — a FULL pack — and a weapon with an empty magazine
/// name and zero rounds, i.e. unloaded. So a trader's ammunition is worth its full
/// `basic_cost` and its guns are worth theirs, with nothing in them. Resolving these names into
/// [`Carried`] needs [`ItemTables`], which the spawn path has no reason to hold, so it stays a
/// separate step the way [`super::loadout::equip`] is a separate step from placement.
///
/// **No restock, ever** — see the module doc. One call, at the moment the body is seated.
#[must_use]
pub fn assortment(trader: &TraderInfo, rng: &mut Lehmer) -> Vec<StockEntry> {
    let mut stock = Vec::new();
    for category in TradeCategory::ASSORTMENT_ORDER {
        for (sys_name, cell) in trader.section(category) {
            let count = stock_count(cell, rng);
            if count != 0 {
                stock.push(StockEntry {
                    category,
                    sys_name: sys_name.clone(),
                    count,
                });
            }
        }
    }
    stock
}

/// `Thing::GetCost()` — vtable slot 4 (`+0x10`), all three implementations.
///
/// ```text
/// BaseThing::GetCost    0x537A50   mov eax,[ecx+0x10]; mov eax,[eax+0x18]; ret
///                                  -> info.basic_cost
///
/// AmmoThing::GetCost    0x537A20   count = [ecx+0x18]; cost = [info+0x18]; cap = [info+0x78]
///                                  cvtdq2ps x3; mulss; divss; cvttss2si
///                                  -> trunc(basic_cost * count / basic_quality)
///
/// WeaponThing::GetCost  0x537A60   magazine = [ecx+0x18]
///                                  if magazine == 0: -> basic_cost
///                                  -> basic_cost + magazine->GetCost()   (the same slot, again)
/// ```
///
/// So **`basic_cost` on an `ammunition.txt` row is the price of a FULL pack** and a partial stack
/// is worth its fraction, truncated: one `standart_shell` out of a 30-round pack costing 25 is
/// `trunc(25 * 1 / 30) == 0`, and only the `max(p, 1)` in [`buy_price`]/[`sell_price`] lifts it off
/// zero. And **a loaded gun is worth its own price plus its magazine's**, recursively through the
/// same slot.
///
/// `AmmoThing::GetCost` is held bit-for-bit by the golden table `ammo_cost.tsv`; the two others are
/// three and eight instructions of integer work with no rounding in them.
///
/// Two port-side judgements, marked as such:
///
/// * a [`Carried::Ammo`] with no count means "as the factory built it", i.e. a full pack
///   ([`super::items::AmmoInfo::stack_cap`]) — that is what `sub_5348D0` writes;
/// * a [`Carried::Weapon`] naming a cartridge but no round count is read as a full magazine
///   ([`super::items::WeaponInfo::magazine_capacity`]), which is the clamp `sub_53BCF0` applies
///   when a magazine is attached. Neither is a recovered fact about the count itself.
///
/// A [`Carried::Key`] has no table row at all (see [`Carried::sys_name`]) and answers `0`, as does
/// anything whose name the tables no longer carry: the original would be reading through a null
/// `ThingInfo` there, which is not a behaviour worth reproducing.
#[must_use]
pub fn cost(item: &Carried, tables: &ItemTables) -> i32 {
    match item {
        // `AmmoThing::GetCost`, 0x537A20.
        Carried::Ammo { ammo, count } => {
            let Some(info) = tables.ammunition.get(ammo.as_str()) else {
                return 0;
            };
            ammo_cost(
                info.common.basic_cost,
                count.unwrap_or_else(|| info.stack_cap()),
                info.stack_cap(),
            )
        }
        // `WeaponThing::GetCost`, 0x537A60: the gun, plus whatever is in it.
        Carried::Weapon {
            weapon,
            ammo,
            rounds,
        } => {
            let Some(info) = tables.weapons.get(weapon.as_str()) else {
                return 0;
            };
            let magazine = ammo
                .as_ref()
                .and_then(|name| tables.ammunition.get(name.as_str()))
                .map_or(0, |shell| {
                    ammo_cost(
                        shell.common.basic_cost,
                        rounds.unwrap_or_else(|| info.magazine_capacity()),
                        shell.stack_cap(),
                    )
                });
            info.common.basic_cost + magazine
        }
        // `BaseThing::GetCost`, 0x537A50, for everything else.
        _ => item
            .sys_name()
            .and_then(|name| tables.common(name))
            .map_or(0, |common| common.basic_cost),
    }
}

/// The arithmetic half of `AmmoThing::GetCost` (`0x537A20`), split out so the golden table can hold
/// it directly: three `cvtdq2ps`, one `mulss`, one `divss`, one `cvttss2si`.
///
/// Every step is single precision in the original, so this is too — computing it in `f64` would
/// disagree the moment `basic_cost * count` passes 2^24. A `basic_quality` of zero divides by zero
/// and the truncation of the resulting infinity is `i32::MIN`, which is why
/// [`truncate_to_i32`] is written literally instead of using Rust's saturating cast.
#[must_use]
pub fn ammo_cost(basic_cost: i32, count: i32, basic_quality: i32) -> i32 {
    let scaled = basic_cost as f32 * count as f32;
    truncate_to_i32(scaled / basic_quality as f32)
}

/// The tail of `sub_57D490` (`0x57D490`) — the PLAYER'S BUY price before the `max(p, 1)` clamp.
///
/// Two entry points, both held by the golden table `trade_buy_factor.tsv`:
///
/// ```text
/// 0x57D4BF  movd xmm0,eax / cvtdq2ps      ; the base price the vtable call returned
/// 0x57D4C7  mulss xmm0,[esi+0x20]         ; field 1 of the cell
/// 0x57D4CE  cvttss2si eax,xmm0            ; hit branch
///
/// 0x57D4D9  movd xmm0,eax / cvtdq2ps      ; miss branch -- there is NO multiply here at all,
/// 0x57D4E2  cvttss2si eax,xmm0            ; which is exactly ×1.0
/// ```
///
/// The miss branch is not "multiply by a default of one": the instruction is absent. That makes it
/// a round trip through `f32` and back, which is NOT the identity on large integers — `2^24 + 1`
/// comes back as `2^24`. No shipped item costs anything like that; the table probes it anyway.
#[must_use]
pub fn buy_factor_apply(base: i32, factor: Option<f32>) -> i32 {
    match factor {
        Some(factor) => truncate_to_i32(base as f32 * factor),
        None => truncate_to_i32(base as f32),
    }
}

/// The tail of `sub_57D420` (`0x57D420`) — the PLAYER'S SELL price before the `max(p, 1)` clamp.
///
/// ```text
/// 0x57D44F  movd xmm0,eax / cvtdq2ps
/// 0x57D457  mulss xmm0,[esi+0x1c]         ; field 2 of the cell
/// 0x57D45E  cvttss2si eax,xmm0
///
/// 0x57D469  movd xmm0,eax / cvtdq2ps      ; miss branch
/// 0x57D471  mulss xmm0,[0x684b14]         ; ...and here the multiply IS present: 0.7f
/// 0x57D47B  cvttss2si eax,xmm0
/// ```
///
/// The asymmetry is the point: an item the trader's column does not list is BOUGHT from the player
/// at seven tenths of its worth and SOLD to the player at full price. `[0x684B14]` holds
/// `33 33 33 3f` in the shipped image, and the golden table proves it by EXECUTING that branch
/// rather than by reading the bytes.
#[must_use]
pub fn sell_factor_apply(base: i32, factor: Option<f32>) -> i32 {
    truncate_to_i32(base as f32 * factor.unwrap_or(DEFAULT_SELL_FACTOR))
}

/// `[0x684B14]`, the multiplier `sub_57D420` falls back on for an item the trader's column does not
/// list: bit pattern `0x3F333333`, i.e. `0.7f`. Its neighbour `[0x684B18]` is `0.95f` and has
/// nothing to do with trading.
pub const DEFAULT_SELL_FACTOR: f32 = f32::from_bits(0x3F33_3333);

/// The price floor `sub_57D790` (`0x57D790`) and `sub_57D4F0` (`0x57D4F0`) end on:
/// `v5 = &a2; if (v4 <= 1) v5 = &v7; v7 = 1; return *v5` — i.e. anything at or below one is one.
///
/// It is a floor on EACH item, not on a transaction: [`sell_all`] sums already-floored prices.
pub const MINIMUM_PRICE: i32 = 1;

/// ≙ `sub_57D790` (`0x57D790`): what the player PAYS this trader for one thing.
///
/// ```text
/// if !trader.trades: return 0                  # the +80 byte, before anything else
/// factors = trader.factors[thing.kind][thing.sys_name]
/// p = trunc(thing.GetCost() * (factors ? field1 : 1.0))
/// return max(p, 1)
/// ```
///
/// Note the gate returns a bare `0` and does NOT go through the clamp — a trader who does not trade
/// prices everything at nothing rather than at one.
#[must_use]
pub fn buy_price(trader: &TraderInfo, item: &Carried, tables: &ItemTables) -> i32 {
    if !trader.trades {
        return 0;
    }
    let factor = TradeCategory::of_carried(item)
        .zip(item.sys_name())
        .and_then(|(category, name)| trader.factors(category, name))
        .map(|factors| factors.buy);
    buy_factor_apply(cost(item, tables), factor).max(MINIMUM_PRICE)
}

/// ≙ `sub_57D4F0` (`0x57D4F0`): what this trader PAYS the player for one thing. Same skeleton as
/// [`buy_price`], with field 2 and the `0.7f` fallback instead of field 1 and none.
#[must_use]
pub fn sell_price(trader: &TraderInfo, item: &Carried, tables: &ItemTables) -> i32 {
    if !trader.trades {
        return 0;
    }
    let factor = TradeCategory::of_carried(item)
        .zip(item.sys_name())
        .and_then(|(category, name)| trader.factors(category, name))
        .map(|factors| factors.sell);
    sell_factor_apply(cost(item, tables), factor).max(MINIMUM_PRICE)
}

/// ≙ `sub_5882C0` (`0x5882C0`): may the player's squad buy this at all?
///
/// `thing->GetInfo()->min_rank (ThingInfo+4) <= rank`, where `rank` is read off the entity named
/// `"player"` (`sub_5166A0`). **This is a gate, not a discount** — nothing anywhere reprices by
/// rank, skill or charisma.
///
/// When there is no `player` entity in the world the original compares against `0xFFFF`, i.e.
/// permits everything; `None` reproduces that rather than defaulting the rank to zero, which would
/// have forbidden everything instead.
#[must_use]
pub fn rank_allows(min_rank: i32, player_rank: Option<i32>) -> bool {
    min_rank <= player_rank.unwrap_or(0xFFFF)
}

/// The squad's money — ONE global `int` (`dword_70FBAC`), not a per-body purse. That is why the
/// screen's widget is called `hero_money` and not `<name>_money`.
///
/// | part | original |
/// |---|---|
/// | getter | `sub_52BCE0` (`0x52BCE0`): `byte_703F5C ? *this : 0x40000000` |
/// | setter | `sub_52F9E0` (`0x52F9E0`): `if (byte_703F5C) *this = value;` else nothing |
/// | singleton | `sub_52BAD0` (`0x52BAD0`) |
/// | start | `dword_703F60` = **100**, read out of the shipped PE |
/// | switch | `byte_703F5C` = **1**, read out of the shipped PE |
///
/// Both defaults come from `.data` and stay there: they would be overwritten by `money` /
/// `start_money` rows of `Scripts/pol/unit_inv.txt`, and the shipped file has neither.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Purse {
    amount: i32,
    /// `byte_703F5C`. When this is off, the getter answers [`Purse::DISABLED_AMOUNT`] and the
    /// setter does nothing — "money is not counted" mode. Shipped value is ON.
    enabled: bool,
}

impl Purse {
    /// `dword_703F60`: what a squad starts with.
    pub const START: i32 = 100;
    /// `0x40000000` — what `sub_52BCE0` answers when money is switched off. Just over a billion,
    /// which is how "you can afford anything" is spelled here.
    pub const DISABLED_AMOUNT: i32 = 0x4000_0000;

    /// A purse with the shipped defaults: [`Self::START`], counting on — the state the singleton
    /// `sub_52BAD0` (`0x52BAD0`) hands out after its lazy initialization from `.data`.
    #[must_use]
    pub fn new() -> Purse {
        Purse {
            amount: Purse::START,
            enabled: true,
        }
    }

    /// The same with the `byte_703F5C` switch stated — for a data overlay that authors
    /// `unit_inv.txt::money`.
    #[must_use]
    pub fn with_switch(amount: i32, enabled: bool) -> Purse {
        Purse { amount, enabled }
    }

    /// ≙ `sub_52BCE0` (`0x52BCE0`).
    #[must_use]
    pub fn amount(&self) -> i32 {
        if self.enabled {
            self.amount
        } else {
            Purse::DISABLED_AMOUNT
        }
    }

    /// ≙ `sub_52F9E0` (`0x52F9E0`) — a no-op while the switch is off, which is what makes the
    /// "money is not counted" mode work without a second code path at every call site.
    pub fn set(&mut self, value: i32) {
        if self.enabled {
            self.amount = value;
        }
    }

    /// ⭐ KDR-147 P9 волна 1: снять кошелёк в сериализуемый снимок — кусок `logic_money`
    /// (`sub_52BAD0`): оба поля, `amount` «сырым» (без пересчёта
    /// [`Self::DISABLED_AMOUNT`]), переключатель рядом.
    #[must_use]
    pub fn saved(&self) -> crate::logic::saves::SavePurse {
        crate::logic::saves::SavePurse {
            amount: self.amount,
            enabled: self.enabled,
        }
    }

    /// ⭐ KDR-147 P9 волна 1: перезаписать кошелёк из сейва — тихая запись обоих полей,
    /// как кусок лоада оригинала.
    pub fn apply_saved(&mut self, saved: &crate::logic::saves::SavePurse) {
        self.amount = saved.amount;
        self.enabled = saved.enabled;
    }
}

impl Default for Purse {
    fn default() -> Self {
        Purse::new()
    }
}

/// Why `sub_5888C0` (`0x5888C0`) refused a purchase, in its own gate order — each variant carries
/// the string key that function posts and the sound it plays
/// (`sub_558BF0(26)` = `logic_denied`; звук играет вызывающий —
/// `GameScene::trade_buy` → [`crate::logic::logic_sounds::CUE_LOGIC_DENIED`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuyRefusal {
    /// Gate 1: [`rank_allows`] said no. Shows `no_rank`, plays `sub_558BF0(26)`.
    Rank,
    /// Gate 2: the purse holds less than the price. Shows `no_money`, plays the same sound.
    Money,
}

/// ≙ `sub_5888C0` (`0x5888C0`): buy one thing.
///
/// ```text
/// if !RankGate(thing):  "no_rank",  sound 26, refuse
/// price = BuyPrice(trader, thing)
/// if Money() < price:   "no_money", sound 26, refuse
/// move the thing to the player
/// SetMoney( Money() - BuyPrice(trader, thing) )      # the price is computed a SECOND time
/// ```
///
/// The double evaluation is reproduced by construction (both calls go through [`buy_price`], which
/// is pure), and named here only because it is the sort of thing a reader later mistakes for a
/// port-side simplification.
///
/// The moving of the item is the caller's job: this returns the price so the caller can complete
/// the transfer, since nothing in `logic/` owns both inventories.
///
/// # Errors
/// [`BuyRefusal`], with neither the purse nor anything else changed.
pub fn buy(
    purse: &mut Purse,
    trader: &TraderInfo,
    item: &Carried,
    tables: &ItemTables,
    min_rank: i32,
    player_rank: Option<i32>,
) -> Result<i32, BuyRefusal> {
    if !rank_allows(min_rank, player_rank) {
        return Err(BuyRefusal::Rank);
    }
    let price = buy_price(trader, item, tables);
    if purse.amount() < price {
        return Err(BuyRefusal::Money);
    }
    purse.set(purse.amount() - price);
    Ok(price)
}

/// ≙ `sub_588B00` (`0x588B00`) over `sub_5875E0` (`0x5875E0`): sell everything sitting in the
/// market area at once.
///
/// The total is `Σ sell_price(item)` — each item is floored at [`MINIMUM_PRICE`] on its own and the
/// SUM is not floored again, so selling ten worthless things is worth ten, not one. `sub_588B00`
/// then plays `sub_558BF0(22)` (`sell_to_trader`) if the area was not empty and hands the items to
/// the trader (звук играет вызывающий — `GameScene::trade_sell` →
/// [`crate::logic::logic_sounds::CUE_SELL_TO_TRADER`]).
#[must_use]
pub fn sell_all(
    purse: &mut Purse,
    trader: &TraderInfo,
    items: &[Carried],
    tables: &ItemTables,
) -> i32 {
    let total: i32 = items
        .iter()
        .map(|item| sell_price(trader, item, tables))
        .sum();
    purse.set(purse.amount() + total);
    total
}

/// ⭐ Блок C: радиус `RadiusHeroScroller` — насколько близко к прилавку надо стоять, чтобы попасть
/// в список бойцов экрана торговли.
///
/// **[ДАН]** образ несёт `dword_710C18 = 1084227584 = 0x40A00000`, то есть ровно `5.0f`, и визитор
/// торговца `sub_572110` (`0x572110`) заполняет скроллер ПОЗИЦИЕЙ ТОРГОВЦА и этим числом. ⇒ кнопки
/// `prev_hero`/`next_hero` листают **не весь отряд**, а только тех, кто стоит внутри шара вокруг
/// прилавка. Записано числом бит, а не литералом `5.0`, ровно по той же причине, что и
/// [`DEFAULT_SELL_FACTOR`]: так видно, что это ИМЕННО те четыре байта образа.
pub const HERO_SCROLLER_RADIUS: f32 = f32::from_bits(0x40A0_0000);

/// Попал ли боец в шар [`HERO_SCROLLER_RADIUS`] вокруг торговца.
///
/// **Доказано дизассемблером:** центр — позиция торговца, радиус — `dword_710C18`
/// (`sub_572110`, `0x572110`).
///
/// **Вывод, не дизассемблер:** тело самого `RadiusHeroScroller` НЕ прочитано, поэтому здесь взято
/// обычное трёхмерное евклидово расстояние с нестрогим сравнением. Плоское (только `x`/`y`)
/// расстояние дало бы другой ответ для бойца этажом выше, и какой из двух вариантов у оригинала —
/// не установлено.
#[must_use]
pub fn within_hero_radius(trader: [f32; 3], hero: [f32; 3]) -> bool {
    let squared: f32 = (0..3).map(|axis| (trader[axis] - hero[axis]).powi(2)).sum();
    squared <= HERO_SCROLLER_RADIUS * HERO_SCROLLER_RADIUS
}

/// Кнопки `prev_hero`/`next_hero` экрана торговли — шаг по `RadiusHeroScroller`, который
/// `sub_572110` (`0x572110`) завёл позицией торговца и радиусом `dword_710C18`: следующий (или
/// предыдущий) боец в списке `heroes`, с заворотом.
///
/// `heroes` — уже отфильтрованный [`within_hero_radius`] список; порядок задаёт вызывающий.
/// `current` вне списка (или `None`) означает «выделен кто-то, кого скроллер не показывает» — тогда
/// возвращается первый элемент, а не `None`: у скроллера всегда есть текущая позиция, и она обязана
/// оказаться внутри его собственного списка.
///
/// `None` только на пустом списке — тогда листать нечего и выделение не трогается.
///
/// ⚠️ Заворот — то же решение, что уже принято для `GameScene::trade_page`, и он **не доказан**:
/// тела скроллера в корпусе нет. Клампинг вместо заворота выглядел бы так же на всех списках
/// длиной 1.
#[must_use]
pub fn scroll_hero(heroes: &[usize], current: Option<usize>, forward: bool) -> Option<usize> {
    let len = heroes.len();
    if len == 0 {
        return None;
    }
    let Some(position) = current.and_then(|body| heroes.iter().position(|&hero| hero == body))
    else {
        return heroes.first().copied();
    };
    let next = if forward {
        (position + 1) % len
    } else {
        (position + len - 1) % len
    };
    heroes.get(next).copied()
}

/// The names of traders killed on some map — `DeadListImp1<IsTraderCondition>`, the singleton at
/// `dword_710E94` (`sub_579300`).
///
/// It is a `std::set<std::string>` at `+12`: `sub_579670` (`0x579670`, the death observer's slot 2)
/// inserts a dead entity's name, `sub_578F70` (`0x578F70`, slot 4) answers whether a name is in it,
/// and `sub_5797F0` (slot 3) serializes it into the save chunk `level_traders_dead_list`.
///
/// **Its lifetime is the GameLogic's, not the map's**, which is exactly what makes "traders
/// remember dying" true across a level change — the roadmap's claim, now confirmed. Persisting it
/// across a save is deferred to M10 along with the rest of level state; what clears it
/// (`sub_579D50`, an observer callback whose sender was not found) is UNRESOLVED and deliberately
/// not guessed at here.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeadTraders {
    names: BTreeSet<String>,
}

impl DeadTraders {
    /// The spawn-record kind `TraderXlsSpawner` (`sub_54D270`, `v57 = 1024`) stamps on a trader,
    /// and the mask `sub_50C4C0` builds `DoNotSpawnKilledEntityRule` with.
    ///
    /// ⚠️ Same number as [`TradeCategory::Scanner`]'s and a completely different namespace: this
    /// one is an entity/spawn kind, that one is a `ThingInfo::kind`.
    pub const TRADERS_SPAWN_KIND: i32 = 1024;

    /// An empty list — nobody has died yet. ≙ the state the singleton `sub_579300` (`0x579300`)
    /// hands out before any death observer has fired.
    #[must_use]
    pub fn new() -> DeadTraders {
        DeadTraders::default()
    }

    /// ≙ `sub_579670` (`0x579670`): remember that this entity died. Inserting a name already in the
    /// set is a no-op, as `std::set::insert` is.
    pub fn record_death(&mut self, name: &str) {
        self.names.insert(name.to_owned());
    }

    /// ≙ `sub_578F70` (`0x578F70`), the list's `Contains`.
    #[must_use]
    pub fn contains(&self, name: &str) -> bool {
        self.names.contains(name)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.names.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// ≙ `GameLogicDetail::DoNotSpawnKilledEntityRule` (`sub_50E6C0`, `0x50E6C0`):
    ///
    /// ```c
    /// return *a2 == *(this + 8)                        // the record's kind == 1024
    ///     && (*(**(this + 4) + 16))(*(this + 4), a2);   // deadList->Contains(entry)
    /// ```
    ///
    /// `true` means "do not seat this record at all". The kind test is what confines it to the
    /// `traders` section — the same rule chain carries a `256`-masked copy for heroes and a
    /// separate one for vehicles.
    #[must_use]
    pub fn blocks(&self, entry: &SpawnEntry) -> bool {
        entry.section == Section::Traders && self.contains(&entry.people)
    }
}

/// A minimal stand-in for the `basic_istringstream` all three cell parsers of this block run on,
/// modelling the two flag behaviours their control flow actually depends on: `good()` (false once
/// EITHER `eofbit` or `failbit` is set) and "a failed extraction leaves the destination alone".
///
/// It is deliberately not a general parser. `>>` on a number skips leading whitespace, takes the
/// longest numeric prefix, and sets `eofbit` when it runs to the end of the input — which is the
/// difference between a cell that yields a stock range and one that does not.
struct Stream<'a> {
    rest: &'a str,
    eof: bool,
    fail: bool,
}

impl<'a> Stream<'a> {
    fn new(text: &'a str) -> Stream<'a> {
        Stream {
            rest: text,
            eof: false,
            fail: false,
        }
    }

    /// `ios_base::good()`: no `eofbit`, no `failbit`, no `badbit`.
    fn good(&self) -> bool {
        !self.eof && !self.fail
    }

    /// `operator>>(char&)` — `_M_formatted_get` in the pseudocode: skip whitespace, take one
    /// character. Its VALUE is never used by any caller in this block (it is the `;` or the `-`),
    /// only its effect on the flags.
    fn separator(&mut self) {
        if !self.good() {
            return;
        }
        self.rest = self.rest.trim_start();
        let mut chars = self.rest.chars();
        match chars.next() {
            // Taking the LAST character does not set `eofbit`: a formatted char extraction only
            // sets it when it tries to read past the end, which is the next extraction's problem.
            Some(_) => self.rest = chars.as_str(),
            None => {
                self.eof = true;
                self.fail = true;
            }
        }
    }

    /// The longest numeric prefix, or `None` (with `failbit` set) when there is none.
    fn token(&mut self) -> Option<&'a str> {
        if !self.good() {
            return None;
        }
        self.rest = self.rest.trim_start();
        let bytes = self.rest.as_bytes();
        let mut end = 0;
        if end < bytes.len() && (bytes[end] == b'+' || bytes[end] == b'-') {
            end += 1;
        }
        while end < bytes.len() && (bytes[end].is_ascii_digit() || bytes[end] == b'.') {
            end += 1;
        }
        let (token, rest) = self.rest.split_at(end);
        if token.is_empty() || token == "+" || token == "-" {
            self.fail = true;
            if rest.is_empty() {
                self.eof = true;
            }
            return None;
        }
        self.rest = rest;
        if rest.is_empty() {
            self.eof = true;
        }
        Some(token)
    }

    fn f32(&mut self) -> Option<f32> {
        let token = self.token()?;
        match token.parse::<f32>() {
            Ok(value) => Some(value),
            Err(_) => {
                self.fail = true;
                None
            }
        }
    }

    /// `operator>>(int&)`: an integer stops at the first non-digit, so `"1.5"` reads as `1` and
    /// leaves `".5"` behind — which is why this takes the numeric token and then its integer
    /// prefix rather than parsing the whole token.
    fn i32(&mut self) -> Option<i32> {
        if !self.good() {
            return None;
        }
        self.rest = self.rest.trim_start();
        let bytes = self.rest.as_bytes();
        let mut end = 0;
        if end < bytes.len() && (bytes[end] == b'+' || bytes[end] == b'-') {
            end += 1;
        }
        while end < bytes.len() && bytes[end].is_ascii_digit() {
            end += 1;
        }
        let (token, rest) = self.rest.split_at(end);
        if token.is_empty() || token == "+" || token == "-" {
            self.fail = true;
            if rest.is_empty() {
                self.eof = true;
            }
            return None;
        }
        self.rest = rest;
        if rest.is_empty() {
            self.eof = true;
        }
        match token.parse::<i32>() {
            Ok(value) => Some(value),
            Err(_) => {
                self.fail = true;
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::items::{AmmoInfo, DamageType, ItemCommon, WeaponInfo};
    use crate::logic::table::encode_cp1251;

    fn table(text: &str) -> TraderTable {
        TraderTable::parse("traders.txt", &encode_cp1251(text), &Locale2::default()).expect("parse")
    }

    /// A miniature `traders.txt` with the shipped shape: header, the two dead text rows, the two
    /// model rows, then two sections.
    fn shipped_shape() -> TraderTable {
        table(concat!(
            "sys_name\tdoshi\ttoru\r\n",
            "properties\t\t\r\n",
            "name\tДоши\tТору\r\n",
            "description\t-\t-\r\n",
            "animations\tscripts/species/army.txt\tscripts/species/army.txt\r\n",
            "skin\tdoshi\ttoru\r\n",
            "weapons\t\t\r\n",
            "amc4\t2;0.6;0\t1;0.5;0\r\n",
            "du\t2;0.6;0.1;1-4\t0\r\n",
            "ammunition\t\t\r\n",
            "standart_shell\t2;0.6;1;0-10\t0\r\n",
        ))
    }

    fn ammo(sys_name: &str, cost: i32, cap: i32) -> AmmoInfo {
        AmmoInfo {
            common: ItemCommon {
                sys_name: sys_name.to_owned(),
                basic_cost: cost,
                ..ItemCommon::default()
            },
            caliber: 0.0,
            shells_effect: String::new(),
            basic_damage: 0,
            additional_damage: 0,
            basic_damage_type: DamageType::None,
            additional_damage_type: DamageType::None,
            range: 0,
            falloff_level: 0,
            damage_falloff: 0,
            basic_quality: cap,
            damage_radius: 0.0,
            trace_effect: String::new(),
            hit_effect: String::new(),
        }
    }

    fn tables_with(weapon_cost: i32, magazine: i32) -> ItemTables {
        let mut tables = ItemTables::default();
        tables
            .ammunition
            .insert("standart_shell".to_owned(), ammo("standart_shell", 25, 30));
        tables.weapons.insert(
            "amc4".to_owned(),
            WeaponInfo {
                common: ItemCommon {
                    sys_name: "amc4".to_owned(),
                    basic_cost: weapon_cost,
                    ..ItemCommon::default()
                },
                basic_quality: magazine,
                ..WeaponInfo::default()
            },
        );
        tables
    }

    #[test]
    fn a_column_is_read_into_sections_and_factors() {
        let traders = shipped_shape();
        let doshi = traders.get("doshi").expect("doshi");
        assert_eq!(doshi.sys_name, "doshi");
        assert_eq!(doshi.skin, "doshi");
        assert_eq!(doshi.animations, "scripts/species/army.txt");
        assert!(doshi.trades, "no trade_for row means the trader trades");
        let amc4 = doshi
            .factors(TradeCategory::Weapons, "amc4")
            .expect("amc4 must have a pair");
        assert_eq!(amc4.buy, 2.0);
        assert_eq!(amc4.sell, 0.6);
    }

    #[test]
    fn a_bare_zero_cell_creates_no_entry_at_all() {
        // `sub_57D830` fails on the `;` and `sub_57D330` stores nothing -- "not stocked", which is
        // a DIFFERENT thing from a pair of zeroes.
        let traders = shipped_shape();
        let toru = traders.get("toru").expect("toru");
        assert!(toru.factors(TradeCategory::Weapons, "du").is_none());
        assert!(toru
            .factors(TradeCategory::Ammunition, "standart_shell")
            .is_none());
    }

    #[test]
    fn the_display_text_comes_from_locale2_and_never_from_the_name_row() {
        let overlay = Locale2::parse(
            "locale2.txt",
            &encode_cp1251("sys_id\ttext\r\ntraders.doshi.name\tДоши-из-оверлея\r\n"),
        )
        .expect("overlay");
        let traders = TraderTable::parse(
            "traders.txt",
            &encode_cp1251("sys_name\tdoshi\r\nname\tДоши-из-таблицы\r\n"),
            &overlay,
        )
        .expect("parse");
        let doshi = traders.get("doshi").expect("doshi");
        assert_eq!(doshi.name, "Доши-из-оверлея");
        // ...and a missing key blanks the field rather than falling back to the table.
        assert_eq!(doshi.description, "");
    }

    #[test]
    fn a_section_runs_to_the_next_section_row() {
        let traders = shipped_shape();
        let doshi = traders.get("doshi").expect("doshi");
        let weapons: Vec<&str> = doshi
            .section(TradeCategory::Weapons)
            .iter()
            .map(|(name, _)| name.as_str())
            .collect();
        assert_eq!(weapons, ["amc4", "du"]);
        assert_eq!(doshi.section(TradeCategory::Ammunition).len(), 1);
        // No `keys` row anywhere: the walk finds no header and yields nothing.
        assert!(doshi.section(TradeCategory::Keys).is_empty());
    }

    #[test]
    fn the_name_and_description_rows_are_not_filed_as_items() {
        // They sit BEFORE the first section header, so `sub_57D900` files them under category 0
        // and the switch drops them.
        let traders = shipped_shape();
        let doshi = traders.get("doshi").expect("doshi");
        for category in TradeCategory::ASSORTMENT_ORDER {
            assert!(doshi.factors(category, "name").is_none());
            assert!(doshi.factors(category, "description").is_none());
        }
    }

    #[test]
    fn a_zero_cell_never_touches_the_rng() {
        let mut rng = Lehmer::new(7);
        let mut reference = Lehmer::new(7);
        assert_eq!(stock_count("0", &mut rng), 0);
        assert_eq!(rng, reference, "the exact-string branch draws nothing");
        // ...whereas any other cell always spends the probability draw, even at probability 0.
        assert_eq!(stock_count("2;0.6;0", &mut rng), 0);
        let _ = reference.next_f32();
        assert_eq!(rng, reference);
    }

    #[test]
    fn a_cell_without_a_range_stocks_exactly_one() {
        // min starts at 1, max at 0, and `good()` is already false because reading the third
        // number hit the end of the cell.
        let mut rng = Lehmer::new(1);
        assert_eq!(stock_count("2;0.6;1", &mut rng), 1);
    }

    #[test]
    fn a_range_never_reaches_its_upper_bound() {
        // "1-2" means exactly one: the draw is [0, max-min-1].
        let mut rng = Lehmer::new(1);
        for _ in 0..64 {
            assert_eq!(stock_count("1;0.6;1;1-2", &mut rng), 1);
        }
        let mut seen = [false; 10];
        let mut rng = Lehmer::new(99);
        for _ in 0..4000 {
            let count = stock_count("2;0.6;1;0-10", &mut rng);
            assert!(count < 10, "0-10 must stay inside 0..=9, saw {count}");
            seen[count as usize] = true;
        }
        assert!(
            seen.iter().all(|hit| *hit),
            "every count in 0..=9 must occur"
        );
    }

    #[test]
    fn probability_one_is_always_in_stock_and_probability_zero_almost_never() {
        let mut rng = Lehmer::new(2024);
        for _ in 0..500 {
            assert_ne!(stock_count("1;1;1;1-4", &mut rng), 0);
        }
        let mut rng = Lehmer::new(2024);
        for _ in 0..500 {
            assert_eq!(stock_count("1;1;0;1-4", &mut rng), 0);
        }
    }

    #[test]
    fn an_inverted_range_yields_the_minimum() {
        let mut rng = Lehmer::new(5);
        assert_eq!(stock_count("1;1;1;4-1", &mut rng), 4);
    }

    #[test]
    fn a_two_field_cell_keeps_the_previous_number_as_its_probability() {
        // The original reads all three floats into one stack slot and a failed extraction leaves
        // it alone, so "1;1" rolls against 1.0 -- always in stock -- rather than against zero.
        let mut rng = Lehmer::new(11);
        for _ in 0..200 {
            assert_eq!(stock_count("1;1", &mut rng), 1);
        }
    }

    #[test]
    fn the_assortment_walks_the_original_section_order() {
        // Two sections, one row each, both certain to stock: the ammunition row must be rolled
        // FIRST, so it must consume the first draw of the stream.
        let traders = table(concat!(
            "sys_name\tx\r\n",
            "weapons\t\r\n",
            "amc4\t1;1;1;1-4\r\n",
            "ammunition\t\r\n",
            "standart_shell\t1;1;1;1-4\r\n",
        ));
        let trader = traders.get("x").expect("x");
        let mut rng = Lehmer::new(31337);
        let stock = assortment(trader, &mut rng);
        assert_eq!(stock.len(), 2);
        assert_eq!(stock[0].category, TradeCategory::Ammunition);
        assert_eq!(stock[0].sys_name, "standart_shell");
        assert_eq!(stock[1].category, TradeCategory::Weapons);

        // ...and the counts are the ones the SAME stream produces in that order.
        let mut reference = Lehmer::new(31337);
        let ammunition = stock_count("1;1;1;1-4", &mut reference);
        let weapon = stock_count("1;1;1;1-4", &mut reference);
        assert_eq!((stock[0].count, stock[1].count), (ammunition, weapon));
    }

    #[test]
    fn a_row_that_rolled_nothing_is_not_in_the_assortment() {
        let traders = table(concat!(
            "sys_name\tx\r\n",
            "weapons\t\r\n",
            "amc4\t1;1;0\r\n",
            "du\t1;1;1;2-3\r\n",
        ));
        let trader = traders.get("x").expect("x");
        let mut rng = Lehmer::new(4);
        let stock = assortment(trader, &mut rng);
        assert_eq!(stock.len(), 1);
        assert_eq!(stock[0].sys_name, "du");
        assert_eq!(stock[0].count, 2);
    }

    #[test]
    fn an_ammunition_stack_is_priced_by_the_fraction_of_a_full_pack() {
        // 25 for 30 rounds: one round is trunc(25/30) == 0 before the floor lifts it.
        assert_eq!(ammo_cost(25, 30, 30), 25);
        assert_eq!(ammo_cost(25, 1, 30), 0);
        assert_eq!(ammo_cost(25, 15, 30), 12);
        assert_eq!(ammo_cost(25, 0, 30), 0);
    }

    #[test]
    fn a_zero_capacity_divides_by_zero_and_truncates_to_the_integer_indefinite() {
        // Rust's saturating `as i32` would say i32::MAX here; `cvttss2si` says i32::MIN.
        assert_eq!(ammo_cost(25, 1, 0), i32::MIN);
        // ...and 0/0 is a NaN, which the same instruction also answers i32::MIN for.
        assert_eq!(ammo_cost(25, 0, 0), i32::MIN);
    }

    #[test]
    fn a_loaded_gun_costs_its_own_price_plus_its_magazine() {
        let tables = tables_with(450, 30);
        let empty = Carried::Weapon {
            weapon: "amc4".to_owned(),
            ammo: None,
            rounds: None,
        };
        assert_eq!(cost(&empty, &tables), 450);
        let loaded = Carried::Weapon {
            weapon: "amc4".to_owned(),
            ammo: Some("standart_shell".to_owned()),
            rounds: Some(30),
        };
        assert_eq!(cost(&loaded, &tables), 450 + 25);
        let half = Carried::Weapon {
            weapon: "amc4".to_owned(),
            ammo: Some("standart_shell".to_owned()),
            rounds: Some(15),
        };
        assert_eq!(cost(&half, &tables), 450 + 12);
    }

    #[test]
    fn an_unloaded_stack_defaults_to_a_full_pack() {
        let tables = tables_with(450, 30);
        let pack = Carried::Ammo {
            ammo: "standart_shell".to_owned(),
            count: None,
        };
        assert_eq!(cost(&pack, &tables), 25);
    }

    #[test]
    fn a_missing_item_is_bought_at_one_and_sold_at_zero_point_seven() {
        let traders = shipped_shape();
        let toru = traders.get("toru").expect("toru");
        let tables = tables_with(450, 30);
        let gun = Carried::Weapon {
            weapon: "amc4".to_owned(),
            ammo: None,
            rounds: None,
        };
        // `toru`'s own amc4 cell is "1;0.5;0", so this one is NOT a miss.
        assert_eq!(buy_price(toru, &gun, &tables), 450);
        assert_eq!(sell_price(toru, &gun, &tables), 225);
        // `du` is a bare "0" for toru: a real miss.
        let mut tables_with_du = tables.clone();
        tables_with_du.weapons.insert(
            "du".to_owned(),
            WeaponInfo {
                common: ItemCommon {
                    sys_name: "du".to_owned(),
                    basic_cost: 450,
                    ..ItemCommon::default()
                },
                ..WeaponInfo::default()
            },
        );
        let du = Carried::Weapon {
            weapon: "du".to_owned(),
            ammo: None,
            rounds: None,
        };
        assert_eq!(buy_price(toru, &du, &tables_with_du), 450);
        assert_eq!(sell_price(toru, &du, &tables_with_du), 315); // trunc(450 * 0.7f)
    }

    #[test]
    fn every_price_is_floored_at_one_but_a_sum_is_not_floored_again() {
        let traders = shipped_shape();
        let doshi = traders.get("doshi").expect("doshi");
        let tables = tables_with(450, 30);
        let single_round = Carried::Ammo {
            ammo: "standart_shell".to_owned(),
            count: Some(1),
        };
        // trunc(25 * 1 / 30) == 0, then the clamp.
        assert_eq!(cost(&single_round, &tables), 0);
        assert_eq!(buy_price(doshi, &single_round, &tables), MINIMUM_PRICE);
        assert_eq!(sell_price(doshi, &single_round, &tables), MINIMUM_PRICE);
        let mut purse = Purse::new();
        let earned = sell_all(
            &mut purse,
            doshi,
            &[single_round.clone(), single_round.clone(), single_round],
            &tables,
        );
        assert_eq!(earned, 3, "three floored ones, not one");
        assert_eq!(purse.amount(), Purse::START + 3);
    }

    #[test]
    fn a_trader_who_does_not_trade_prices_everything_at_zero() {
        let traders = shipped_shape();
        let mut doshi = traders.get("doshi").expect("doshi").clone();
        doshi.trades = false;
        let tables = tables_with(450, 30);
        let gun = Carried::Weapon {
            weapon: "amc4".to_owned(),
            ammo: None,
            rounds: None,
        };
        // Note: NOT floored at one -- the gate returns before the clamp.
        assert_eq!(buy_price(&doshi, &gun, &tables), 0);
        assert_eq!(sell_price(&doshi, &gun, &tables), 0);
    }

    #[test]
    fn rank_is_a_gate_and_an_absent_player_permits_everything() {
        assert!(rank_allows(0, Some(0)));
        assert!(rank_allows(3, Some(3)));
        assert!(!rank_allows(4, Some(3)));
        assert!(
            rank_allows(9000, None),
            "no `player` entity compares to 0xFFFF"
        );
        assert!(!rank_allows(0x1_0000, None));
    }

    #[test]
    fn the_purse_starts_at_a_hundred_and_the_switch_makes_it_stop_counting() {
        let mut purse = Purse::new();
        assert_eq!(purse.amount(), 100);
        purse.set(30);
        assert_eq!(purse.amount(), 30);

        let mut off = Purse::with_switch(30, false);
        assert_eq!(off.amount(), Purse::DISABLED_AMOUNT);
        off.set(0);
        assert_eq!(
            off.amount(),
            Purse::DISABLED_AMOUNT,
            "the setter is a no-op"
        );
    }

    #[test]
    fn buying_checks_rank_then_money_and_debits_the_price() {
        let traders = shipped_shape();
        let doshi = traders.get("doshi").expect("doshi");
        let tables = tables_with(450, 30);
        let gun = Carried::Weapon {
            weapon: "amc4".to_owned(),
            ammo: None,
            rounds: None,
        };
        let mut purse = Purse::new();
        // Rank is checked FIRST: a rich squad with the wrong rank still gets `Rank`.
        purse.set(100_000);
        assert_eq!(
            buy(&mut purse, doshi, &gun, &tables, 5, Some(1)),
            Err(BuyRefusal::Rank)
        );
        assert_eq!(purse.amount(), 100_000);
        // doshi buys weapons at ×2.
        assert_eq!(buy(&mut purse, doshi, &gun, &tables, 0, Some(1)), Ok(900));
        assert_eq!(purse.amount(), 100_000 - 900);
        purse.set(899);
        assert_eq!(
            buy(&mut purse, doshi, &gun, &tables, 0, Some(1)),
            Err(BuyRefusal::Money)
        );
        assert_eq!(purse.amount(), 899, "a refused purchase changes nothing");
        // ...and exactly the price is enough: the test is `Money() < price`.
        purse.set(900);
        assert_eq!(buy(&mut purse, doshi, &gun, &tables, 0, Some(1)), Ok(900));
        assert_eq!(purse.amount(), 0);
    }

    #[test]
    fn the_dead_list_blocks_only_traders_and_only_by_name() {
        let mut dead = DeadTraders::new();
        assert!(dead.is_empty());
        dead.record_death("doshi");
        dead.record_death("doshi");
        assert_eq!(dead.len(), 1, "std::set::insert of a known name is a no-op");
        assert!(dead.contains("doshi"));
        assert!(!dead.contains("toru"));
        assert_eq!(DeadTraders::TRADERS_SPAWN_KIND, 1024);
    }

    // ---------------------------------------------------------------------------------------
    // ⭐ Блок C: RadiusHeroScroller -- радиус 5.0 и листание бойцов экрана торговли.
    // ---------------------------------------------------------------------------------------

    /// Мутационный тест на само число: `dword_710C18` — это `0x40A00000`, и никакое другое.
    #[test]
    fn the_hero_scroller_radius_is_exactly_the_images_own_five() {
        assert_eq!(HERO_SCROLLER_RADIUS.to_bits(), 0x40A0_0000);
        assert_eq!(HERO_SCROLLER_RADIUS, 5.0);
        assert_eq!(HERO_SCROLLER_RADIUS.to_bits() as i32, 1_084_227_584);
    }

    #[test]
    fn the_radius_is_a_sphere_around_the_trader_and_its_edge_is_inclusive() {
        let trader = [10.0, 20.0, 3.0];
        assert!(within_hero_radius(trader, trader), "нулевое расстояние");
        // Ровно на границе: 3-4-5.
        assert!(within_hero_radius(trader, [13.0, 24.0, 3.0]));
        assert!(!within_hero_radius(trader, [13.001, 24.0, 3.0]));
        // Высота считается: боец этажом выше выпадает из списка.
        assert!(!within_hero_radius(trader, [10.0, 20.0, 9.0]));
        assert!(within_hero_radius(trader, [10.0, 20.0, 7.5]));
    }

    #[test]
    fn scrolling_walks_the_list_both_ways_and_wraps() {
        let heroes = [4usize, 7, 9];
        assert_eq!(scroll_hero(&heroes, Some(4), true), Some(7));
        assert_eq!(
            scroll_hero(&heroes, Some(9), true),
            Some(4),
            "заворот вперёд"
        );
        assert_eq!(scroll_hero(&heroes, Some(7), false), Some(4));
        assert_eq!(
            scroll_hero(&heroes, Some(4), false),
            Some(9),
            "заворот назад"
        );
    }

    #[test]
    fn a_selection_outside_the_radius_scrolls_onto_the_first_body_in_it() {
        let heroes = [4usize, 7];
        // 12 не в списке -- скроллер обязан встать на СВОЙ первый элемент, а не отказаться.
        assert_eq!(scroll_hero(&heroes, Some(12), true), Some(4));
        assert_eq!(scroll_hero(&heroes, Some(12), false), Some(4));
        assert_eq!(scroll_hero(&heroes, None, true), Some(4));
    }

    #[test]
    fn an_empty_radius_scrolls_nowhere() {
        assert_eq!(scroll_hero(&[], Some(3), true), None);
        assert_eq!(scroll_hero(&[], None, false), None);
    }

    /// Список из одного бойца: любое листание оставляет его же — и это ловит мутанта, который
    /// вернул бы `None` (то есть «выделение снято») на одноэлементном списке.
    #[test]
    fn a_single_body_in_the_radius_stays_selected_however_hard_you_scroll() {
        assert_eq!(scroll_hero(&[6], Some(6), true), Some(6));
        assert_eq!(scroll_hero(&[6], Some(6), false), Some(6));
    }
}
