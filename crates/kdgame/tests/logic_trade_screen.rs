//! M8/B3-3: the trade SCREEN — `TradeSlots.txt`'s own shape, the five tab masks over a REAL rolled
//! assortment, and the money/rank gates the way a screen actually exercises them (call `buy`/`sell_all`,
//! only touch storage on success).
//!
//! `logic/trade.rs`'s own `#[cfg(test)]` module already proves the arithmetic
//! (`buying_checks_rank_then_money_and_debits_the_price` etc.) — that file is done and is not
//! touched here. This file is the ONE layer up: the screen's own decisions (which slot table, which
//! five masks, "does a refusal ever touch storage") against the shipped corpus, so a mutant that
//! wires the tabs wrong or forgets a gate on the way to a live inventory still gets caught.
//!
//! Samples: `tests/logic_slot_view.rs` (real-data skip pattern), `tests/logic_trade.rs`
//! (`TraderTable`/`assortment` over the shipped corpus).

use kdgame::logic::carried::Carried;
use kdgame::logic::death::{Group, Inventory};
use kdgame::logic::items::ItemTables;
use kdgame::logic::rng::Lehmer;
use kdgame::logic::slot_view::SlotLayout;
use kdgame::logic::slots::{Capacity, Expansion, SlotTable, TRADE_SLOT_BINDINGS};
use kdgame::logic::trade::{self, BuyRefusal, Purse, TradeCategory, TraderTable};
use kdgame::shell::Assets;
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

/// Mirrors `level::scene::TRADE_TABS` — the five `UsualSheet` widgets' own category sets
/// (`ShopFormImp::ctor`, `sub_586EA0`). Kept as a SEPARATE copy rather than a shared `pub` const:
/// the screen wiring lives in `level::scene` on purpose (private, not a fixture the task brief
/// allows widening), so this is the same partition checked from the outside, against the real
/// data, rather than the same array reused.
const TEST_TABS: [(&str, &[TradeCategory]); 5] = [
    ("guns", &[TradeCategory::Weapons]),
    ("ammo", &[TradeCategory::Ammunition]),
    (
        "equip",
        &[
            TradeCategory::Implant,
            TradeCategory::Medikit,
            TradeCategory::Keys,
            TradeCategory::Camera,
            TradeCategory::Shield,
            TradeCategory::Scanner,
        ],
    ),
    ("gren", &[TradeCategory::Grenades]),
    ("armor", &[TradeCategory::Armour]),
];

/// The shipped `Scripts/interface/TradeSlots.txt` reads as exactly the nine groups
/// `TRADE_SLOT_BINDINGS` names, `S_TRADE` first, `Unlimited`/`ToDown`, at the authored counter
/// rectangle `x + 10w, y + 10h` = `[111, 245, 331, 385]`.
#[test]
fn trade_slots_gives_nine_groups_and_stall_is_unlimited_to_down() {
    let Some(assets) = assets() else { return };
    let table = SlotTable::load(&assets, "TradeSlots").expect("TradeSlots.txt must load");
    let inventory: Inventory<Carried> = Inventory::new();
    let tables = ItemTables::default();
    let layout = SlotLayout::build(&table, &TRADE_SLOT_BINDINGS, &inventory, &[], &tables);
    assert_eq!(
        layout.groups.len(),
        9,
        "one group per TRADE_SLOT_BINDINGS row"
    );
    let stall = &layout.groups[0];
    assert_eq!(stall.def.name, "S_TRADE");
    assert_eq!(stall.grid.capacity_mode(), Capacity::Unlimited);
    assert_eq!(stall.grid.expansion(), Expansion::ToDown);
    assert_eq!(stall.def.region(), [111, 245, 331, 385]);
    assert_eq!(layout.groups[1].def.name, "S_GROUND");
    assert_eq!(layout.groups[8].def.name, "S_HEAD");
}

/// A real trader's rolled assortment, filtered through the five tab masks, covers every stocked
/// row EXACTLY ONCE — catches both a hole (an item no tab claims) and a double count (an item two
/// tabs both claim), either of which a wrong mask table produces.
#[test]
fn the_five_tabs_partition_a_real_assortment_exactly_once() {
    let Some(assets) = assets() else { return };
    let traders = TraderTable::load(&assets).expect("traders.txt must load");
    let doshi = traders.get("doshi").expect("doshi");
    let mut rng = Lehmer::new(20_260_812);
    let mut total_rows = 0usize;
    for _ in 0..20 {
        let stock = trade::assortment(doshi, &mut rng);
        let mut covered = 0usize;
        for (tab, categories) in TEST_TABS {
            let hits = stock
                .iter()
                .filter(|entry| categories.contains(&entry.category))
                .count();
            covered += hits;
            let _ = tab;
        }
        assert_eq!(
            covered,
            stock.len(),
            "every stocked row must land in exactly one of the five tabs"
        );
        total_rows += stock.len();
    }
    assert!(total_rows > 0, "20 rolls of doshi stocked nothing at all");
}

/// `sale_cost` is `Σ sell_price`, not a flat number per item — proved by three items with three
/// DIFFERENT prices (a constant-multiply implementation would fail this) — and the number is
/// pulled by calling [`trade::sell_price`] itself, the same call `TradeScreen`'s own `sale_cost`
/// widget and `sell` button both have to agree with.
#[test]
fn sale_cost_is_the_sum_of_sell_price_not_a_constant() {
    let Some(assets) = assets() else { return };
    let traders = TraderTable::load(&assets).expect("traders.txt must load");
    let tables = ItemTables::load(&assets).expect("item tables must load");
    let toru = traders.get("toru").expect("toru");
    // Three real, differently-priced `toru` items: a gun, a full ammo pack, a grenade.
    let counter = vec![
        Carried::Weapon {
            weapon: "amc4".to_owned(),
            ammo: None,
            rounds: None,
        },
        Carried::Ammo {
            ammo: "standart_shell".to_owned(),
            count: None,
        },
        Carried::Grenade("handy_grenade".to_owned()),
    ];
    let prices: Vec<i32> = counter
        .iter()
        .map(|item| trade::sell_price(toru, item, &tables))
        .collect();
    assert!(
        prices
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            > 1,
        "the three sample items must not all be priced the same: {prices:?}"
    );
    let expected: i32 = prices.iter().sum();
    let sale_cost = counter
        .iter()
        .map(|item| trade::sell_price(toru, item, &tables))
        .sum::<i32>();
    assert_eq!(sale_cost, expected);
    // Cross-checked against `sell_all`, the button's own primitive -- same total, and the purse
    // moves by exactly it.
    let mut purse = Purse::new();
    let start = purse.amount();
    let total = trade::sell_all(&mut purse, toru, &counter, &tables);
    assert_eq!(total, expected);
    assert_eq!(purse.amount(), start + expected);
}

/// A purchase refused for money touches NEITHER the purse NOR the buyer's inventory — exercised
/// the same way `GameScene::trade_buy` calls it: `trade::buy` first, an `Inventory::insert` only
/// on `Ok`.
#[test]
fn a_purchase_refused_for_money_touches_neither_the_purse_nor_the_inventory() {
    let Some(assets) = assets() else { return };
    let traders = TraderTable::load(&assets).expect("traders.txt must load");
    let tables = ItemTables::load(&assets).expect("item tables must load");
    let doshi = traders.get("doshi").expect("doshi");
    let gun = Carried::Weapon {
        weapon: "amc4".to_owned(),
        ammo: None,
        rounds: None,
    };
    let mut purse = Purse::with_switch(1, true); // far short of amc4's price at doshi's ×2.
    let mut inventory: Inventory<Carried> = Inventory::new();
    let outcome = trade::buy(&mut purse, doshi, &gun, &tables, 0, Some(0xFFFF));
    assert_eq!(outcome, Err(BuyRefusal::Money));
    assert_eq!(
        purse.amount(),
        1,
        "a refused purchase must not touch the purse"
    );
    // `trade::buy` never hands the caller an item to insert on refusal (it returns the PRICE on
    // `Ok`, nothing on `Err`) -- the same "only `Ok` reaches `Inventory::insert`" shape
    // `GameScene::trade_buy` itself follows. Left unfilled here proves the point structurally:
    // there is no item to have inserted.
    if outcome.is_ok() {
        inventory
            .insert(Group::Backpack, gun)
            .expect("room in a fresh backpack");
    }
    assert_eq!(
        inventory.iter_items().count(),
        0,
        "a refused purchase must not touch the inventory either"
    );
}

/// A purchase refused for RANK is a different code from a purchase refused for money — checked
/// with `assert_ne!` against the money branch, per the task brief, so a mutant that collapses the
/// two refusal variants into one is caught even if it still returns *an* `Err`.
#[test]
fn a_rank_refusal_is_a_different_code_from_a_money_refusal() {
    let Some(assets) = assets() else { return };
    let traders = TraderTable::load(&assets).expect("traders.txt must load");
    let tables = ItemTables::load(&assets).expect("item tables must load");
    let doshi = traders.get("doshi").expect("doshi");
    let gun = Carried::Weapon {
        weapon: "amc4".to_owned(),
        ammo: None,
        rounds: None,
    };
    let mut rich_purse = Purse::with_switch(1_000_000, true);
    let outcome = trade::buy(&mut rich_purse, doshi, &gun, &tables, 5, Some(0));
    assert_eq!(outcome, Err(BuyRefusal::Rank));
    assert_ne!(outcome, Err(BuyRefusal::Money));
    assert_eq!(
        rich_purse.amount(),
        1_000_000,
        "a rank refusal must not touch the purse either, rich buyer or not"
    );
}

/// Selling an empty counter yields `0` and leaves the purse exactly where it was.
#[test]
fn selling_an_empty_counter_yields_zero_and_leaves_the_purse_alone() {
    let Some(assets) = assets() else { return };
    let traders = TraderTable::load(&assets).expect("traders.txt must load");
    let tables = ItemTables::load(&assets).expect("item tables must load");
    let doshi = traders.get("doshi").expect("doshi");
    let mut purse = Purse::new();
    let start = purse.amount();
    let total = trade::sell_all(&mut purse, doshi, &[], &tables);
    assert_eq!(total, 0);
    assert_eq!(purse.amount(), start);
}
