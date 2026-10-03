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

// Блок C: RadiusHeroScroller -- радиус 5.0 и листание бойцов экрана торговли.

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
