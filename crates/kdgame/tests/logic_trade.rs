//! Headless real-data gate for the trading economy (M8, block 7): the shipped
//! `Scripts/Logic/traders.txt`, its 15 columns, and what they price and stock.
//!
//! The arithmetic itself is held by `oracle_m8_trade.rs` (golden tables taken by EXECUTING
//! `kdgame.exe`'s own bytes). This file holds the SHAPE of the shipped data instead: the counts a
//! reader that quietly lost a section, misread a quoted cell or dropped the transposition would
//! change.

use kdgame::logic::carried::Carried;
use kdgame::logic::grid::Grid;
use kdgame::logic::items::ItemTables;
use kdgame::logic::locale2::Locale2;
use kdgame::logic::people::PeopleTables;
use kdgame::logic::rng::Lehmer;
use kdgame::logic::spawn::{load_spawn_table, Section};
use kdgame::logic::spawn_runtime::{populate_into, Occupancy};
use kdgame::logic::trade::{self, TradeCategory, TraderTable};
use kdgame::shell::Assets;
use std::collections::BTreeSet;
use std::path::PathBuf;

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";

fn assets() -> Option<Assets> {
    let base = std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR));
    if !base.is_dir() {
        eprintln!("skip: KDR game dir unavailable ({})", base.display());
        return None;
    }
    Some(Assets::new(base))
}

/// The 15 shipped columns, in the file's own order — the same list
/// `tests/logic_spawn.rs::every_traders_section_name_is_a_trader_column_of_traders_txt` checks the
/// spawn tables against.
const TRADERS: [&str; 15] = [
    "doshi", "samlee", "toru", "luize", "toshi", "terry", "tom", "mila", "dorby", "chris", "mary",
    "olby", "rob", "barry", "ed",
];

/// How many item rows each section carries, measured on the shipped file. `keys` is a section the
/// READER knows (`sub_57D580` code 14) and the DATA never uses.
const SECTION_ROWS: [(TradeCategory, usize); 10] = [
    (TradeCategory::Weapons, 48),
    (TradeCategory::Ammunition, 61),
    (TradeCategory::Grenades, 9),
    (TradeCategory::Armour, 13),
    (TradeCategory::Medikit, 3),
    (TradeCategory::Scanner, 2),
    (TradeCategory::Camera, 1),
    (TradeCategory::Shield, 2),
    (TradeCategory::Implant, 12),
    (TradeCategory::Keys, 0),
];

#[test]
fn the_shipped_table_reads_as_fifteen_traders() {
    let Some(assets) = assets() else { return };
    let traders = TraderTable::load(&assets).expect("traders.txt must load");
    let names: Vec<&str> = traders.traders.keys().map(String::as_str).collect();
    let mut expected = TRADERS.to_vec();
    expected.sort_unstable();
    assert_eq!(names, expected, "15 trader columns, keyed by their header");
}

#[test]
fn every_section_has_the_shipped_number_of_rows_for_every_trader() {
    let Some(assets) = assets() else { return };
    let traders = TraderTable::load(&assets).expect("traders.txt must load");
    for name in TRADERS {
        let trader = traders.get(name).expect(name);
        for (category, rows) in SECTION_ROWS {
            assert_eq!(
                trader.section(category).len(),
                rows,
                "{name}: section {:?}",
                category
            );
        }
    }
    // 151 item rows in nine used sections, plus six non-item rows and nine section headers, is
    // the 166 property rows `tests/logic_tables.rs` already pins for this file.
    let used: usize = SECTION_ROWS.iter().map(|(_, rows)| rows).sum();
    assert_eq!(used, 151);
}

/// Every cell of the shipped file is EITHER a bare `"0"` (no entry at all) OR a three-or-more field
/// cell that yields a price pair. 1554 + 711 = 2265 = 151 rows × 15 traders, with nothing left over
/// — which is what proves the reader is not silently dropping a shape it does not understand.
#[test]
fn every_shipped_cell_is_either_a_bare_zero_or_a_price_pair() {
    let Some(assets) = assets() else { return };
    let traders = TraderTable::load(&assets).expect("traders.txt must load");
    let (mut priced, mut unpriced) = (0usize, 0usize);
    for name in TRADERS {
        let trader = traders.get(name).expect(name);
        for (category, _) in SECTION_ROWS {
            for (item, cell) in trader.section(category) {
                match trader.factors(category, item) {
                    Some(_) => priced += 1,
                    None => {
                        assert_eq!(cell, "0", "{name}/{item}: an unparsed cell that is not `0`");
                        unpriced += 1;
                    }
                }
            }
        }
    }
    assert_eq!((priced, unpriced), (1554, 711));
    assert_eq!(priced + unpriced, 151 * 15);
}

/// Every item a trader column names is a real record of one of the five item tables, in the table
/// its SECTION implies — the cross-check that the section-to-table mapping is right rather than
/// merely plausible. 151 of 151 resolve.
#[test]
fn every_item_row_names_a_record_of_the_table_its_section_implies() {
    let Some(assets) = assets() else { return };
    let traders = TraderTable::load(&assets).expect("traders.txt must load");
    let items = ItemTables::load(&assets).expect("item tables must load");
    let trader = traders.get("doshi").expect("doshi");
    let mut checked = 0;
    for (category, _) in SECTION_ROWS {
        for (name, _) in trader.section(category) {
            let known = match category {
                TradeCategory::Weapons => items.weapons.contains_key(name),
                TradeCategory::Ammunition => items.ammunition.contains_key(name),
                TradeCategory::Grenades => items.grenades.contains_key(name),
                TradeCategory::Armour => items.armors.contains_key(name),
                // The last five sections all resolve into `equipment.txt`: the table has no
                // separate columns for them, only a shared `type` field.
                _ => items.equipment.contains_key(name),
            };
            assert!(known, "{name} ({category:?}) is in no item table");
            checked += 1;
        }
    }
    assert_eq!(checked, 151);
}

/// The trader's displayed text comes from `Scripts/pol/locale2.txt` and never from the table's own
/// `name`/`description` rows, which `sub_57D900` files under category `0` and drops.
#[test]
fn the_display_text_is_the_locale2_overlay() {
    let Some(assets) = assets() else { return };
    let traders = TraderTable::load(&assets).expect("traders.txt must load");
    let overlay = Locale2::load(&assets).expect("locale2 must load");
    assert_eq!(
        overlay.keys_with_prefix("traders").len(),
        30,
        "15 names + 15 descriptions"
    );
    for name in TRADERS {
        let trader = traders.get(name).expect(name);
        assert_eq!(trader.name, overlay.field("traders", name, "name"));
        assert!(!trader.name.is_empty(), "{name} has a display name");
        assert_eq!(
            trader.description,
            overlay.field("traders", name, "description")
        );
    }
    // The one description that independently confirms which field is which: `toru`'s weapon cells
    // are all `"1;0.5;0"`, and his description spells the same two numbers out.
    let toru = traders.get("toru").expect("toru");
    assert!(
        toru.description.contains("1.0") && toru.description.contains("0.5"),
        "toru's shipped description: {:?}",
        toru.description
    );
    let amc4 = toru
        .factors(TradeCategory::Weapons, "amc4")
        .expect("toru sells amc4");
    assert_eq!((amc4.buy, amc4.sell), (1.0, 0.5));
}

/// All 15 traders trade: `TraderInfo+80` starts at `1` and only a `trade_for` row could lower it,
/// and no shipped column has one.
#[test]
fn every_shipped_trader_trades() {
    let Some(assets) = assets() else { return };
    let traders = TraderTable::load(&assets).expect("traders.txt must load");
    for name in TRADERS {
        assert!(traders.get(name).expect(name).trades, "{name}");
    }
}

/// Rolling the whole shipped corpus: every column, many seeds. Nothing may stock an item its own
/// column does not list, and the whole thing has to stay inside the ranges the cells authorize.
#[test]
fn rolling_every_shipped_column_stays_inside_the_authored_ranges() {
    let Some(assets) = assets() else { return };
    let traders = TraderTable::load(&assets).expect("traders.txt must load");
    let mut rng = Lehmer::new(20_260_811);
    let mut ever_stocked: BTreeSet<String> = BTreeSet::new();
    let mut total = 0u64;
    for _ in 0..40 {
        for name in TRADERS {
            let trader = traders.get(name).expect(name);
            for entry in trade::assortment(trader, &mut rng) {
                let cell = trader
                    .section(entry.category)
                    .iter()
                    .find(|(item, _)| *item == entry.sys_name)
                    .map(|(_, cell)| cell.clone())
                    .expect("a stocked item must come from its own section");
                assert_ne!(
                    cell, "0",
                    "{name}/{} was stocked from a `0` cell",
                    entry.sys_name
                );
                let fields: Vec<&str> = cell.split(';').collect();
                let high = match fields.get(3) {
                    // `min-max` -> the count is [min, max - 1].
                    Some(range) => range
                        .split('-')
                        .nth(1)
                        .and_then(|max| max.parse::<u32>().ok())
                        .map(|max| max.saturating_sub(1))
                        .unwrap_or(1),
                    // No range at all -> exactly one.
                    None => 1,
                };
                assert!(
                    entry.count >= 1 && entry.count <= high,
                    "{name}/{}: rolled {} out of {cell:?}",
                    entry.sys_name,
                    entry.count
                );
                ever_stocked.insert(entry.sys_name.clone());
                total += u64::from(entry.count);
            }
        }
    }
    assert!(
        total > 0,
        "40 passes over 15 columns stocked nothing at all"
    );
    eprintln!(
        "traders: {} distinct items ever stocked over 40 passes, {total} units",
        ever_stocked.len()
    );
}

/// Prices on the shipped corpus: every item every trader lists is worth at least one, and the two
/// directions are ordered the way the data intends (the trader sells dearer than it buys) on the
/// overwhelming majority of rows.
#[test]
fn every_shipped_price_is_at_least_one_and_mostly_favours_the_trader() {
    let Some(assets) = assets() else { return };
    let traders = TraderTable::load(&assets).expect("traders.txt must load");
    let items = ItemTables::load(&assets).expect("item tables must load");
    let (mut priced, mut trader_wins) = (0usize, 0usize);
    for name in TRADERS {
        let trader = traders.get(name).expect(name);
        for (category, _) in SECTION_ROWS {
            for (item, _) in trader.section(category) {
                let Some(carried) = carried_of(category, item) else {
                    continue;
                };
                let buy = trade::buy_price(trader, &carried, &items);
                let sell = trade::sell_price(trader, &carried, &items);
                assert!(buy >= 1, "{name}/{item}: buy price {buy}");
                assert!(sell >= 1, "{name}/{item}: sell price {sell}");
                priced += 1;
                if buy >= sell {
                    trader_wins += 1;
                }
            }
        }
    }
    assert_eq!(priced, 151 * 15);
    assert_eq!(
        trader_wins, priced,
        "no shipped cell lets the player sell an item back for more than it costs"
    );
}

/// The wiring, end to end on shipped data: load a real level, run BOTH spawn passes the way
/// `level::scene::load_population` does, and check that every trader body that got a hex also got
/// its column rolled.
///
/// This is the closest this block gets to "run it and look at it": traders are not rendered yet
/// (`KNOWN_DIVERGENCES:1236`) and there is no trading screen, so nothing about a trader's stock is
/// visible on screen — but the roll really does happen on every level load, and this is what says
/// so against the shipped tables rather than a fixture.
///
/// Eleven shipped levels place traders (15 rows corpus-wide, per
/// `tests/logic_spawn.rs`); the four with more than one are swept here.
#[test]
fn every_trader_seated_on_a_shipped_level_gets_a_rolled_assortment() {
    let Some(assets) = assets() else { return };
    let people = PeopleTables::load(&assets).expect("people tables must load");
    let mut seated = 0usize;
    let mut with_stock = 0usize;
    let mut units = 0u64;
    for level in ["china_town", "club_out", "spacetrade", "stone_park", "bar"] {
        let Ok(grid_bytes) = assets.grid_bytes(level) else {
            continue;
        };
        let grid = Grid::parse(level, &grid_bytes).expect("grid");
        let table = load_spawn_table(&assets, level).expect("spawn table");
        let mut rng = Lehmer::new(0xC0FF_EE42);
        let mut occupied = Occupancy::new(grid.hexes.len());
        for phase in [-1, 0] {
            let population = populate_into(&table, &grid, &people, phase, &mut rng, &mut occupied);
            for (index, body) in population.placed.iter().enumerate() {
                if body.section != Section::Traders {
                    assert!(
                        !population.trader_stock.contains_key(&index),
                        "{level}: a non-trader body carries stock"
                    );
                    continue;
                }
                seated += 1;
                let stock = population
                    .trader_stock
                    .get(&index)
                    .unwrap_or_else(|| panic!("{level}: trader {} has no stock", body.person));
                if !stock.is_empty() {
                    with_stock += 1;
                }
                for entry in stock {
                    assert!(entry.count >= 1);
                    units += u64::from(entry.count);
                }
            }
        }
    }
    assert!(seated >= 5, "expected several traders, seated {seated}");
    assert_eq!(
        with_stock, seated,
        "every shipped trader column stocks something"
    );
    eprintln!("traders seated: {seated}, {units} units of merchandise rolled");
}

/// A [`Carried`] shaped like the thing `TraderThingFactory` builds for that section: an unloaded
/// weapon, a full pack of ammunition, a bare everything-else.
fn carried_of(category: TradeCategory, name: &str) -> Option<Carried> {
    Some(match category {
        TradeCategory::Weapons => Carried::Weapon {
            weapon: name.to_owned(),
            ammo: None,
            rounds: None,
        },
        TradeCategory::Ammunition => Carried::Ammo {
            ammo: name.to_owned(),
            count: None,
        },
        TradeCategory::Grenades => Carried::Grenade(name.to_owned()),
        TradeCategory::Armour => Carried::Armor(name.to_owned()),
        TradeCategory::Medikit => Carried::Medikit {
            equipment: name.to_owned(),
            charge: None,
        },
        TradeCategory::Scanner => Carried::Scanner(name.to_owned()),
        TradeCategory::Camera => Carried::Camera(name.to_owned()),
        TradeCategory::Shield => Carried::Shield(name.to_owned()),
        TradeCategory::Implant => Carried::Implant(name.to_owned()),
        // No shipped column has a `keys` section, and a key has no table row to price against.
        TradeCategory::Keys => return None,
    })
}
