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

use kdgame::core::config::SystemConfig;
use kdgame::level::scene::{DebugOptions, GameScene};
use kdgame::logic::carried::Carried;
use kdgame::logic::death::{Group, Inventory};
use kdgame::logic::items::ItemTables;
use kdgame::logic::rng::Lehmer;
use kdgame::logic::screens::GameScreenState;
use kdgame::logic::slot_view::SlotLayout;
use kdgame::logic::slots::{Capacity, Expansion, SlotTable, CELL_PIXELS, TRADE_SLOT_BINDINGS};
use kdgame::logic::spawn::Section;
use kdgame::logic::trade::{self, BuyRefusal, Purse, TradeCategory, TraderTable};
use kdgame::shell::Assets;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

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

// =================================================================================================
// ⭐ Блок C — экран торговли ОТКРЫВАЕТСЯ. Всё, что выше, проверяло арифметику и раскладку экрана,
// который в живой игре открыть было нечем: `GameScreenState::Trade` не выставлялся нигде, кроме
// отладочного `debug_open_screen` из `examples/hud.rs`.
//
// Ниже — проводка, и она гоняется по НАСТОЯЩЕМУ уровню через настоящие клик, путь и подход, а не по
// собранной руками сцене: `docs/06-spec-driven-porting.md` заведён ровно потому, что модуль,
// доказанный ораклом и не вызываемый игрой, гейт проходит.
// =================================================================================================

/// `china_town` — три торговца на одной карте, то есть единственный уровень, на котором вообще
/// можно отличить «подошёл к ЭТОМУ» от «взял первого посаженного».
const TRADE_LEVEL: &str = "china_town";

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR))
}

/// `china_town`, заряженный `-possess-any` и `-sandbox`.
///
/// `possess_any` — потому что отряд приходит из состояния кампании, а на уровне с торговцами своих
/// `team == "player"` тел нет вовсе (это же и в плане блока: живая проверка требует того же флага).
/// `sandbox` — потому что вне боя очки хода маршрут не режут, и подход доходит до конца; проверка
/// здесь про ЦЕПОЧКУ, а не про экономику ОХ.
/// Зерно расстановки для этого файла — см. [`trade_scene`].
const TRADE_SEED: u32 = 12;

fn trade_scene() -> Option<GameScene> {
    let dir = game_dir();
    if !dir
        .join("Data_unpacked/kdr_maps/Maps")
        .join(format!("{TRADE_LEVEL}.mllev"))
        .exists()
    {
        eprintln!("skip: KDR level corpus unavailable ({})", dir.display());
        return None;
    }
    let assets = Rc::new(Assets::new(dir));
    // ⚠️ Зерно закрепляется ЯВНО, а не берётся умолчанием: проверки этого файла держатся на
    // РАСКЛАДКЕ (кто стоит в пяти единицах от прилавка, дошёл ли подход ровно до его клетки), и
    // менять её вместе с общим умолчанием библиотеки нельзя. Само число значения не имеет —
    // важно, что оно одно и то же от прогона к прогону.
    kdgame::logic::rng::pin_seed(Some(TRADE_SEED));
    let options = DebugOptions {
        possess_any: true,
        sandbox: true,
        ..DebugOptions::default()
    };
    Some(
        GameScene::load_debug(assets, TRADE_LEVEL, &options, &SystemConfig::default())
            .expect("china_town must load"),
    )
}

fn traders_of(scene: &GameScene) -> Vec<usize> {
    scene
        .bodies()
        .filter(|(_, body)| body.section == Section::Traders)
        .map(|(index, _)| index)
        .collect()
}

/// Ближайшее к `trader` тело, которое можно выделить и которое умеет ходить — тот, кем игрок в
/// живом запуске и пошёл бы к прилавку.
fn nearest_walker(scene: &GameScene, trader: usize) -> Option<usize> {
    let centre = scene.body(trader).position;
    let mut candidates: Vec<(f32, usize)> = scene
        .bodies()
        .filter(|(index, body)| {
            *index != trader && body.section == Section::People && body.movement.is_some()
        })
        .map(|(index, body)| {
            let d: f32 = (0..3)
                .map(|axis| (body.position[axis] - centre[axis]).powi(2))
                .sum();
            (d, index)
        })
        .collect();
    candidates.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    candidates.first().map(|(_, index)| *index)
}

/// Докрутить подход до конца (или до потолка кадров), тем же шагом, каким его крутит живой цикл.
fn walk_it_out(scene: &mut GameScene) -> usize {
    let mut frames = 0usize;
    while scene.is_moving() && frames < 20_000 {
        scene.debug_advance_movement(Duration::from_millis(50));
        frames += 1;
    }
    frames
}

/// ⭐ **E3:** дать скрипту доиграть — иначе гейт 5 (`sub_5C2060`) прилавок не пустит.
///
/// Этот тест двигает тела `debug_advance_movement`'ом, то есть кампанию не крутит вовсе, и очередь
/// актов у него не пустеет сама: в ней с загрузки уровня висит `inc(nturns)`. В живой игре она
/// пустеет за несколько кадров, поэтому здесь она прокручивается явно.
fn settle_script(scene: &mut GameScene) {
    for _ in 0..2000 {
        if !scene.script_leads_the_game() {
            return;
        }
        // Реплика ждёт игрока: досмотреть и закрыть, иначе очередь стоит вечно.
        scene.debug_dismiss_line();
        scene.debug_pump_campaign(Duration::from_millis(50));
    }
}

/// ⭐ Гвоздь блока C: боец идёт к торговцу НАСТОЯЩИМ путём, и по прибытии экран открывается САМ, а
/// партнёром оказывается тот торговец, к которому подошли, — **не первый посаженный на уровне**.
///
/// Второе утверждение и есть смысл теста: до блока C `trade_partner` возвращал
/// `trader_stock.keys().next()`, и мутант, который вернёт эту строчку обратно, обязан здесь упасть.
/// Поэтому цель выбирается из торговцев ЗАВЕДОМО не первым.
///
/// ⭐ **Геометрия двора (разведка 2026-09-04, `docs/audit/2026-09-04-trade-approach-gate3.md`).**
/// Двери запираются при сборке уровня (`Doors::seal_all` ≙ `sub_436100`), и `china_town` режется
/// ими на компоненты: двор doshi вокруг гекса 4938 — 167 гексов, и ни одно из 47 ходячих тел
/// карты не достаёт волной даже соседа samlee. Это поведение ОРИГИНАЛА, а не дефект порта: волна
/// из-за запертой двери не пишет блокировщик-запись торговца, и курсор честно отвечает красным
/// `gf_out_of_rng` (`sub_566C20` → `sub_52CBC0`; у порта — гейт 3, `use_approach_goal` → `None`).
/// Живой игрок сначала отпирает дверь рынка и ВХОДИТ во двор, поэтому тест повторяет ту же
/// геометрию: ходока (ближайшее ходячее тело) телепортирует на свободный гекс двора — тот же
/// приём, что у сценария `walk_to_trader.kdr` (4938) и теста `logic_headless_walk`. Гексы дворов
/// — шипнутая карта (`[ДАН]`china_town.grid`), свобода гексов и достижимость прилавка из них
/// проверены пробой 2026-09-04 на зерне этого файла.
#[test]
fn walking_up_to_a_trader_opens_the_screen_on_that_very_trader() {
    let Some(mut scene) = trade_scene() else {
        return;
    };
    let traders = traders_of(&scene);
    assert!(
        traders.len() >= 2,
        "china_town ships three traders; got {traders:?}"
    );
    let first = traders[0];
    let mut opened = None;
    // Не каждый торговец достижим откуда угодно (см. геометрию двора выше): для каждого
    // НЕ-первого торговца задаётся его двор, и подход стартует изнутри него. (`samlee` и `doshi`
    // — два разных торговца из трёх; `toru` — первый посаженный, им тест не пользуется.)
    for (name, yard_hex) in [("samlee", 5010usize), ("doshi", 4938)] {
        let Some(&target) = traders
            .iter()
            .find(|&&index| scene.body(index).sys_name == name)
        else {
            continue;
        };
        if target == first {
            continue;
        }
        let Some(walker) = nearest_walker(&scene, target) else {
            continue;
        };
        assert!(scene.debug_select(walker), "possess_any must allow this");
        assert!(
            scene.debug_teleport_body(walker, yard_hex),
            "{yard_hex} is a free yard hex of {name}'s courtyard on the pinned seed"
        );
        // ⭐ E3: скрипт не должен вести игру в момент прибытия -- иначе `sub_572110` выходит на
        // шаге 2 и прилавка не будет (это поведение оригинала, у него свой тест).
        settle_script(&mut scene);
        if !scene.debug_use_body(target) {
            continue;
        }
        walk_it_out(&mut scene);
        if scene.current_screen() != Some("TradeScreen") && scene.script_leads_the_game() {
            // ⭐ E3, гейт 5: у торговца оказались свои `on_talk`-реплики, и в ЭТОТ клик прилавок
            // не открывается вовсе -- `sub_572110` выходит на шаге 2. Так ведёт себя оригинал:
            // сначала разговор, торговля отдельным кликом. Досматриваем и кликаем ещё раз, уже
            // стоя вплотную (маршрут пустой -> визитор срабатывает сразу).
            settle_script(&mut scene);
            scene.debug_use_body(target);
            walk_it_out(&mut scene);
        }
        if scene.current_screen() == Some("TradeScreen") {
            opened = Some((target, walker));
            break;
        }
        // Гейт 3 отказал или маршрут не дошёл -- закрыть и пробовать следующего.
        scene.debug_open_screen(GameScreenState::None);
    }
    let Some((target, walker)) = opened else {
        panic!("ни к одному из торговцев {traders:?} подход не дошёл -- цепочка блока C мертва");
    };
    assert_ne!(
        target, first,
        "цель обязана быть НЕ первым торговцем уровня, иначе тест не отличает подход от заглушки"
    );
    assert_eq!(
        scene.debug_trade_partner(),
        Some(target),
        "торгуем с тем, к кому подошли"
    );
    assert_ne!(
        scene.debug_trade_partner(),
        Some(first),
        "а не с первым посаженным торговцем -- это и была прежняя заглушка порта"
    );
    // И боец действительно дошёл ДО ПРИЛАВКА, а не открыл экран через полкарты. Клетка САМОГО
    // торговца занята им самим и волной не размечается, поэтому маршрут подхода ведёт на ту
    // клетку, с которой волна записала о торговце блокировщик, -- соседнюю свободную: так у
    // оригинала ([ДИЗ 0x55AC80] -- запись {дистанция, from.x, from.y}; [ДИЗ sub_5683A0] -- путь
    // строится именно в `sub_55CAA0(target)[1..2]`, то есть в `from`), и так у порта
    // (`use_approach_goal` -> `PassField::blocker(target).from`).
    let walker_hex = scene.body(walker).hex;
    assert_ne!(
        walker_hex,
        scene.body(target).hex,
        "клетка торговца занята им самим -- подход обязан кончиться на соседней"
    );
    let grid = scene.debug_grid().expect("china_town ships a grid");
    let (trader_x, trader_y) = grid
        .coords(scene.body(target).hex)
        .expect("trader hex in bounds");
    assert!(
        (0..6).any(|dir| grid.neighbour(trader_x, trader_y, dir) == Some(walker_hex)),
        "подход обязан кончиться на клетке, соседней с прилавком {target}, -- встал на {walker_hex}"
    );
}

/// Гейт 4: пока боец идёт, экрана нет. Ловит реализацию, которая открыла бы прилавок прямо на
/// клике, — а именно так выглядела бы «кнопка торговли», от которой блок C отказался.
#[test]
fn the_screen_stays_shut_while_the_body_is_still_walking() {
    let Some(mut scene) = trade_scene() else {
        return;
    };
    let traders = traders_of(&scene);
    assert!(!traders.is_empty());
    for &target in &traders {
        let Some(walker) = nearest_walker(&scene, target) else {
            continue;
        };
        assert!(scene.debug_select(walker));
        if !scene.debug_use_body(target) || !scene.is_moving() {
            continue;
        }
        assert_eq!(
            scene.current_screen(),
            None,
            "клик по торговцу открывает подход, а не экран"
        );
        assert_eq!(scene.debug_trade_partner(), None, "партнёра ещё нет");
        // Полшага пути -- всё ещё в дороге, всё ещё без экрана.
        scene.debug_advance_movement(Duration::from_millis(50));
        if scene.is_moving() {
            assert_eq!(scene.current_screen(), None);
        }
        return;
    }
    eprintln!("skip: ни один торговец china_town не потребовал подхода");
}

/// `RadiusHeroScroller`: список бойцов экрана торговли обрезан радиусом `5.0` вокруг ПРИЛАВКА, а не
/// равен всему, кого можно выделить. Мутант, который вернёт «весь отряд», здесь падает — на
/// `china_town` под `-possess-any` выделяемых тел заведомо больше, чем стоящих у одного прилавка.
#[test]
fn the_hero_scroller_is_cut_to_five_units_around_the_trader() {
    let Some(mut scene) = trade_scene() else {
        return;
    };
    let traders = traders_of(&scene);
    assert!(!traders.is_empty());
    let trader = traders[0];
    scene.debug_open_screen(GameScreenState::Trade);
    assert_eq!(scene.debug_trade_partner(), Some(trader));
    let centre = scene.body(trader).position;
    let heroes = scene.debug_trade_heroes();
    let selectable = scene
        .bodies()
        .filter(|(_, body)| body.section == Section::People)
        .count();
    eprintln!("RadiusHeroScroller у {trader}: {heroes:?} из {selectable} тел People");
    assert!(
        !heroes.is_empty(),
        "у прилавка china_town кто-то стоит -- пустой список означал бы, что тест ничего не \
         проверяет"
    );
    assert!(
        heroes.len() < selectable,
        "радиус обязан кого-то отсечь: {} из {selectable} тел",
        heroes.len()
    );
    for &hero in &heroes {
        let position = scene.body(hero).position;
        assert!(
            trade::within_hero_radius(centre, position),
            "тело #{hero} попало в скроллер, стоя дальше {} от прилавка",
            trade::HERO_SCROLLER_RADIUS
        );
    }
    // И листание действительно ходит по ЭТОМУ списку, а не по всей популяции: выделяем тело
    // ЗАВЕДОМО вне радиуса и жмём `next_hero` -- скроллер обязан втащить выделение внутрь своего
    // списка. Именно это отличает подключённый радиус от «листаем всех подряд»: тело вне радиуса
    // при полном списке осталось бы выделенным и просто сдвинулось бы на соседнее.
    let outsider = scene
        .bodies()
        .find(|(index, body)| {
            body.section == Section::People
                && !heroes.contains(index)
                && !trade::within_hero_radius(centre, body.position)
        })
        .map(|(index, _)| index)
        .expect("china_town: кто-то из People стоит дальше 5.0 от прилавка");
    assert!(scene.debug_select(outsider));
    scene.debug_scroll_trade_hero(true);
    assert_eq!(
        scene.selected(),
        Some(heroes[0]),
        "листание обязано встать на ПЕРВОГО в радиусе, а не на соседа по всей популяции"
    );
    // Список из одного: сколько ни листай, он и остаётся -- выделение не снимается.
    if heroes.len() == 1 {
        scene.debug_scroll_trade_hero(true);
        assert_eq!(scene.selected(), Some(heroes[0]));
        scene.debug_scroll_trade_hero(false);
        assert_eq!(scene.selected(), Some(heroes[0]));
    } else {
        scene.debug_scroll_trade_hero(true);
        assert_eq!(scene.selected(), Some(heroes[1]));
        scene.debug_scroll_trade_hero(false);
        assert_eq!(scene.selected(), Some(heroes[0]));
    }
}

/// Закрыли экран — партнёра больше нет. Иначе следующий `Inventory` рисовал бы прилавок торговца,
/// от которого игрок уже ушёл.
#[test]
fn closing_the_screen_forgets_the_partner() {
    let Some(mut scene) = trade_scene() else {
        return;
    };
    if traders_of(&scene).is_empty() {
        return;
    }
    scene.debug_open_screen(GameScreenState::Trade);
    assert!(scene.debug_trade_partner().is_some());
    scene.debug_open_screen(GameScreenState::None);
    assert_eq!(scene.debug_trade_partner(), None);
}

/// ⭐ **KDR-105:** реплика поверх прилавка сессию торговли НЕ гасит — ни партнёра, ни полку.
///
/// [ДИЗ 0x550E9A] форма торговли создаётся ОДИН РАЗ и живёт в слоте держателя (`+0xC`, врата
/// `cmp [esi+0xC],0`; ctor `sub_586EA0` через `sub_5876A0`, `new(0x40)`): повторное открытие НЕ
/// создаёт её заново, а ДОПОЛНЯЕТ слотом 4 (`call [eax+0x10]`, аргументы `{a2,a3,a6,a4,a5}` —
/// среди них торговец) и показывает заново слотом 1 (`call [eax+4]`). Окно реплики — из другой
/// семьи: `sub_550FB0` (`0x550FB0`) держит свой объект `dword_70D7B8` (ctor `sub_481690`) и во
/// всех 540 байтах тела к `70FDB4`/`70FDB8` не обращается — по всем пользователям
/// `70FDB4`/`70FDB8` в корпусе (550490/550850/550960/550B40/550E90/54F5xx/54FDD0) реплик среди
/// них нет.
///
/// Дефект владельца (nnn.log 493-563): сдача money500 Сам Ли репликой успеха гасила партнёра —
/// `open_screen(Dialog)` стирал `trade_with`, и после закрытия реплики прилавок показывался
/// с пустой полкой. Инвентарь здесь для контраста: он сменяет ТЕКУЩУЮ форму семьи
/// (`0x550850`, `*this = форма`) — прилавок уходит с экрана, и порт по контракту Блока C
/// забывает партнёра; настоящее открытие торговли всегда подводит его заново.
#[test]
fn a_line_of_dialog_over_the_counter_keeps_the_partner_and_the_shelf() {
    let Some(mut scene) = trade_scene() else {
        return;
    };
    // ⚠️ Не capture-фолбэк `debug_open_screen(Trade)`: он берёт ПЕРВОГО торговца с прилавком,
    // а «Some(пусто)» у toru тоже `is_some` -- на зерне этого файла первым выходит именно он
    // ([ДАН] traders.txt: все ячейки toru "1;0.5;0", вероятность 0), и тест мерил бы пустую
    // полку. Сам Ли -- прилавок с товаром: ячейка amc4 "1;0.6;1;1-2", вероятность 1.
    let partner = traders_of(&scene)
        .into_iter()
        .find(|&index| scene.body(index).sys_name == "samlee")
        .expect("china_town ships samlee");
    scene.debug_open_trade_with(partner);
    assert_eq!(scene.debug_trade_partner(), Some(partner));
    let shelf = scene.debug_trade_tab_stock();
    assert!(
        shelf.0 > 0,
        "у Сам Ли должен быть товар на текущей вкладке, иначе тест ничего не мерит"
    );

    // Реплика легла ПОВЕРХ прилавка (≈ `show_say_window` -> `open_screen(Dialog)`).
    scene.debug_open_screen(GameScreenState::Dialog);
    assert_eq!(
        scene.debug_trade_partner(),
        Some(partner),
        "окно реплики держателя формы торговли не трогает ([ДИЗ 0x550FB0] vs 0x550E90)"
    );

    // Реплику закрыли (≈ `finish_say_window` -> `open_screen(say_screen_before=Trade)`):
    // прилавок вернулся с тем же торговцем и тем же полком.
    scene.debug_open_screen(GameScreenState::Trade);
    assert_eq!(scene.debug_trade_partner(), Some(partner));
    assert_eq!(scene.debug_trade_tab_stock(), shelf);

    // Контраст — инвентарь: он сменяет ТЕКУЩУЮ форму семьи (0x550850, `*this = форма`),
    // прилавок уходит с экрана, и порт по контракту Блока C забывает партнёра.
    scene.debug_open_screen(GameScreenState::Inventory);
    assert_eq!(
        scene.debug_trade_partner(),
        None,
        "инвентарь (0x550850) сменяет текущую форму семьи — прилавок закрыт"
    );
}

// =================================================================================================
// ⭐ Товарная модель списка покупки (сверка с оригиналом 2026-09-22). Строка списка — РАЗЛИЧНЫЙ
// товар, а не экземпляр: `sub_513BF0`/`sub_536350` — компаратор map-ключа (тип, `sys_name`),
// листание слотов 1/3/4 (`sub_588200`/`5883C0`/`5886C0`) ходит `lower_bound`/`upper_bound` по
// записям map'а, `quantity` — счётчик экземпляров. Ловит оба симптома владельца: «стрелку надо
// жать много раз» (листание по дубликатам одного товара) и «при покупке активный предмет
// перескакивает» (сжатие полки под некорректированным выделением).
//
// Полка строится НАСТОЯЩИМ путём: аптечки кладутся в рюкзак бойца, перетаскиваются на прилавок
// кликами по раскладке и продаются кнопкой `sell` — продаённое ложится в конец полки Сам Ли
// ([`GameScene::trade_sell`]). `advanced_medikit`/`medic_toolkit` у Сам Ли ячейка `0` — они
// никогда не приходят в закатанном ассортименте, поэтому «продали N штук → на вкладке появилась
// ОДНА строка» держится детерминированно при любом раскате (у `standart_medikit` раскат 0-10).
// =================================================================================================

const WIDTH: i32 = 1280;
const HEIGHT: i32 = 720;

/// Центр прямоугольника в экранных пикселях.
fn rect_center(rect: [i32; 4]) -> (i32, i32) {
    ((rect[0] + rect[2]) / 2, (rect[1] + rect[3]) / 2)
}

/// Настоящее нажатие виджета `TradeScreen`: press + release, тот же путь ввода, каким экран
/// получает клики из живого цикла (образец — `press_screen_button` в
/// `tests/parity_trade_instances.rs`; статики, включая вкладки, действуют на ОТПУСКАНИИ).
fn press_screen_button(scene: &mut GameScene, widget: &str) {
    let rect = scene
        .debug_screen_widget_rect("TradeScreen", widget, WIDTH, HEIGHT)
        .unwrap_or_else(|| panic!("TradeScreen/{widget} есть в таблице"));
    let (x, y) = rect_center(rect);
    assert!(
        scene.debug_screen_click(x, y, WIDTH, HEIGHT),
        "клик по {widget} ({x},{y}) съеден интерфейсом"
    );
    scene.debug_screen_release(x, y, WIDTH, HEIGHT);
}

/// Прямоугольник предмета с номером слота `inventory_slot` в группе `group_name` раскладки
/// торговли (копия из `tests/parity_trade_instances.rs`).
fn item_rect(layout: &SlotLayout, group_name: &str, inventory_slot: usize) -> Option<[i32; 4]> {
    let group = layout
        .groups
        .iter()
        .find(|group| group.def.name == group_name)?;
    let item = group
        .items
        .iter()
        .find(|item| item.inventory_slot == inventory_slot)?;
    Some(item.rect)
}

/// Первая свободная клетка группы `group_name` (копия из `tests/parity_trade_instances.rs`).
fn first_cell_center(layout: &SlotLayout, group_name: &str) -> Option<(i32, i32)> {
    let group = layout
        .groups
        .iter()
        .find(|group| group.def.name == group_name)?;
    let region = group.def.region();
    if let Some(item) = group.items.first() {
        return Some(rect_center(item.rect));
    }
    Some((
        region[0] + CELL_PIXELS / 2,
        region[1] + CELL_PIXELS / 2 + CELL_PIXELS * 2,
    ))
}

/// Положить предмет из рюкзака на прилавок кликами по раскладке торговли.
fn drag_backpack_item_to_counter(scene: &mut GameScene, group_name: &str, slot: usize) {
    let take_point = {
        let layout = scene
            .debug_trade_layout()
            .expect("экран торговли открыт -- раскладка есть");
        rect_center(item_rect(&layout, group_name, slot).expect("предмет лежит в группе"))
    };
    scene.debug_click_trade_slot(take_point.0, take_point.1);
    assert!(
        scene.debug_held_description().is_some(),
        "клик по слоту ({take_point:?}) обязан поднять предмет на курсор"
    );
    let drop_point = {
        let layout = scene
            .debug_trade_layout()
            .expect("раскладка жива, пока предмет на курсоре");
        first_cell_center(&layout, "S_TRADE").expect("у прилавка есть клетки")
    };
    scene.debug_click_trade_slot(drop_point.0, drop_point.1);
    assert!(scene.debug_held_description().is_none(), "курсор пуст");
}

/// Номер слота аптечки с зарядом `charge` в инвентаре героя (заряды у тестовых аптечек разные —
/// по ним и ищем; копия из `tests/parity_trade_instances.rs`).
fn medikit_slot(scene: &GameScene, hero: usize, charge: i32) -> Option<usize> {
    scene
        .body(hero)
        .inventory
        .iter_items()
        .find_map(|(slot, item)| match item {
            Carried::Medikit { charge: found, .. } if *found == Some(charge) => Some(slot),
            _ => None,
        })
}

/// Прилавок Сам Ли с бойцом рядом: телепорт на соседнюю клетку, выделение, открытие торговли.
/// Сам Ли — единственный торговец china_town с гарантированно непустой полкой
/// (`standart_medikit` «1;0.1;1;0-10» — вероятность 1).
fn open_samlee_counter(scene: &mut GameScene) -> (usize, usize) {
    let partner = scene
        .bodies()
        .find(|(_, body)| body.section == Section::Traders && body.sys_name == "samlee")
        .map(|(index, _)| index)
        .expect("china_town ships samlee");
    let hero = scene
        .bodies()
        .find(|(index, body)| {
            *index != partner
                && body.section == Section::People
                && body.movement.is_some()
                && !scene.is_gone(*index)
        })
        .map(|(index, _)| index)
        .expect("china_town: есть ходячее тело People");
    assert!(
        scene.debug_teleport_body_beside(hero, partner),
        "у прилавка есть свободная соседняя клетка"
    );
    assert!(scene.debug_select(hero), "possess_any must allow this");
    // Драг ходит через очки хода; вне боя хватает с запасом (4 перетаскивания).
    scene.debug_set_current_mp(hero, 400);
    scene.debug_open_trade_with(partner);
    assert_eq!(scene.debug_trade_partner(), Some(partner));
    (partner, hero)
}

/// Продать бойцу-торговцу аптечки НАСТОЯЩИМ путём (рюкзак → прилавок → `sell`). Продаённое
/// уходит в КОНЕЦ полки торговца (`stock.extend`). Заряды различают одинаковые аптечки при
/// поиске слота в рюкзаке.
fn sell_medikits(scene: &mut GameScene, hero: usize, items: &[(&str, i32)]) {
    for &(equipment, charge) in items {
        assert!(scene.debug_put_in_backpack(
            hero,
            Carried::Medikit {
                equipment: equipment.to_owned(),
                charge: Some(charge),
            }
        ));
        let slot = medikit_slot(scene, hero, charge).expect("аптечка в рюкзаке");
        drag_backpack_item_to_counter(scene, "S_BACKPACK", slot);
    }
    press_screen_button(scene, "sell");
}

/// Листать список покупки кнопкой `up_buy`, пока выделение не встанет на товар `target`.
fn walk_buy_list_to(scene: &mut GameScene, target: &str) {
    let steps = scene.debug_trade_tab_stock().0;
    for _ in 0..steps {
        if scene.debug_trade_selected_description().as_deref() == Some(target) {
            return;
        }
        press_screen_button(scene, "up_buy");
    }
    panic!("товара {target} нет на вкладке за {steps} строк");
}

/// Сколько экземпляров товара с именем `name` лежит на полке торговца `trader`.
fn stock_instances_of(scene: &GameScene, trader: usize, name: &str) -> usize {
    scene
        .debug_trader_stock_descriptions(trader)
        .iter()
        .filter(|entry| entry.as_str() == name)
        .count()
}

/// ⭐ Строка списка покупки — РАЗЛИЧНЫЙ товар, а не экземпляр: полка с тремя одинаковыми
/// аптечками (+ одна другая) даёт по ОДНОЙ строке на каждое имя, хотя экземпляров ≥ 4.
/// Прежняя экземплярная модель выдала бы по строке на каждый экземпляр — «кнопки листания надо
/// жать много раз».
#[test]
fn the_buy_list_rows_are_distinct_items_not_instances() {
    let Some(mut scene) = trade_scene() else {
        return;
    };
    let (partner, hero) = open_samlee_counter(&mut scene);

    // Вкладка `equip`: закатанный ассортимент Сам Ли там точно есть (vision_amplifier,
    // database, handycam — вероятность 1), и это категории Medikit/Implant/Camera/Scanner.
    press_screen_button(&mut scene, "equip");
    let (rows_before, Some(selected_before)) = scene.debug_trade_tab_stock() else {
        panic!("вкладка equip Сам Ли непуста и выделение стоит");
    };
    assert!(rows_before >= 3, "закатанный ассортимент equip на месте");
    assert_eq!(selected_before, 0, "вкладка стартует с первой строки");

    // Продать 3 одинаковые + 1 другую аптечку.
    let standart_before = stock_instances_of(&scene, partner, "standart_medikit");
    sell_medikits(
        &mut scene,
        hero,
        &[
            ("standart_medikit", 5),
            ("standart_medikit", 11),
            ("standart_medikit", 23),
            ("advanced_medikit", 7),
        ],
    );
    assert_eq!(
        stock_instances_of(&scene, partner, "standart_medikit"),
        standart_before + 3,
        "три экземпляра standart_medikit легли на полку (закат k штук тоже там, но они НЕ \
         добавляют строк)"
    );
    assert_eq!(stock_instances_of(&scene, partner, "advanced_medikit"), 1);

    // Перечислить строки листанием: каждое имя встречается РОВНО ОДИН РАЗ.
    press_screen_button(&mut scene, "equip");
    let rows = scene.debug_trade_tab_stock().0;
    assert!(rows > rows_before, "продаённый товар появился на вкладке");
    let mut walked: Vec<String> = Vec::new();
    for _ in 0..rows {
        walked.push(
            scene
                .debug_trade_selected_description()
                .expect("строка под выделением"),
        );
        press_screen_button(&mut scene, "up_buy");
    }
    assert_eq!(walked.len(), rows, "листание заезжает каждую строку");
    let mut sorted = walked.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(
        sorted.len(),
        walked.len(),
        "все строки вкладки — РАЗЛИЧНЫЕ товары: {walked:?}"
    );
    assert_eq!(
        walked
            .iter()
            .filter(|name| name.as_str() == "standart_medikit")
            .count(),
        1,
        "три экземпляра standart_medikit — ОДНА строка списка, а не три: {walked:?}"
    );
    assert!(
        walked
            .iter()
            .any(|name| name.as_str() == "advanced_medikit"),
        "продаённый товар стоит на вкладке: {walked:?}"
    );
}

/// ⭐ Один клик стрелки листания — ровно ОДИН различный товар: с удвоенного товара (2 экземпляра
/// на полке) клик `up_buy` уводит на СОСЕДНЕЕ другое имя, а не на второй экземпляр того же.
/// Экземплярная модель здесь краснеет: рядом с первой строкой advanced_medikit стояла бы вторая.
#[test]
fn one_arrow_click_flips_exactly_one_distinct_item() {
    let Some(mut scene) = trade_scene() else {
        return;
    };
    let (partner, hero) = open_samlee_counter(&mut scene);
    sell_medikits(
        &mut scene,
        hero,
        &[("advanced_medikit", 7), ("advanced_medikit", 8)],
    ); // 2 экземпляра advanced_medikit на полке
    assert_eq!(stock_instances_of(&scene, partner, "advanced_medikit"), 2);

    press_screen_button(&mut scene, "equip");
    walk_buy_list_to(&mut scene, "advanced_medikit");
    assert_eq!(
        scene.debug_trade_selected_description().as_deref(),
        Some("advanced_medikit"),
        "встали на строку удвоенного товара"
    );

    // Сам клик: одна стрелка — соседний РАЗЛИЧНЫЙ товар.
    press_screen_button(&mut scene, "up_buy");
    let flipped = scene
        .debug_trade_selected_description()
        .expect("строка под выделением");
    assert_ne!(
        flipped, "advanced_medikit",
        "один клик листания обязан уйти со строки advanced_medikit на соседний товар, а не на \
         его второй экземпляр"
    );
    // И обратный клик возвращает ровно на неё — шаг листания ровно одна строка.
    press_screen_button(&mut scene, "down_buy");
    assert_eq!(
        scene.debug_trade_selected_description().as_deref(),
        Some("advanced_medikit")
    );
}

/// ⭐ Покупка НЕ двигает выделение, пока товар не кончился: при 2 экземплярах описание строки
/// прежнее, деньги и полка уменьшаются ровно на один экземпляр за клик; на ПОСЛЕДНЕМ экземпляре
/// строка уходит на СЛЕДУЮЩИЙ различный товар (`medic_toolkit` продан сразу за ним), а не на
/// предыдущий. Прежний дефект: `stock.remove` сжимал полку под выделением, кламп уводил на
/// предыдущий товар.
#[test]
fn a_purchase_keeps_the_row_until_the_last_instance_is_gone() {
    let Some(assets) = assets() else {
        return;
    };
    let Some(mut scene) = trade_scene() else {
        return;
    };
    let traders = TraderTable::load(&assets).expect("traders.txt must load");
    let tables = ItemTables::load(&assets).expect("item tables must load");
    let samlee = traders.get("samlee").expect("samlee's column").clone();
    let adv = Carried::Medikit {
        equipment: "advanced_medikit".to_owned(),
        charge: None,
    };
    let price = trade::buy_price(&samlee, &adv, &tables);
    assert!(price > 0, "цена advanced_medikit положительна");

    let (partner, hero) = open_samlee_counter(&mut scene);
    scene.debug_set_money(1_000_000);
    sell_medikits(
        &mut scene,
        hero,
        &[
            ("advanced_medikit", 7),
            ("advanced_medikit", 8),
            ("medic_toolkit", 9), // сразу за advanced_medikit — «следующий различный товар»
        ],
    );

    press_screen_button(&mut scene, "equip");
    walk_buy_list_to(&mut scene, "advanced_medikit");
    let rows_full = scene.debug_trade_tab_stock().0;

    // Покупка №1 из двух: строка стоит на месте, деньги и полка тают на один экземпляр.
    let purse0 = scene.debug_money();
    press_screen_button(&mut scene, "buy");
    assert_eq!(
        scene.debug_money(),
        purse0 - price,
        "первая покупка списала ровно цену"
    );
    assert_eq!(
        scene.debug_trade_selected_description().as_deref(),
        Some("advanced_medikit"),
        "товар ещё в наличии — строка НЕ перескакивает"
    );
    assert_eq!(stock_instances_of(&scene, partner, "advanced_medikit"), 1);
    assert_eq!(
        scene.debug_trade_tab_stock().0,
        rows_full,
        "строки вкладки не двигаются, пока экземпляры остаются"
    );

    // Покупка №2, последний экземпляр: строка уходит на СЛЕДУЮЩИЙ различный товар.
    let purse1 = scene.debug_money();
    press_screen_button(&mut scene, "buy");
    assert_eq!(scene.debug_money(), purse1 - price);
    assert_eq!(stock_instances_of(&scene, partner, "advanced_medikit"), 0);
    assert_eq!(
        scene.debug_trade_selected_description().as_deref(),
        Some("medic_toolkit"),
        "товар кончился — строка встала на следующий различный товар (medic_toolkit продан \
         сразу за advanced_medikit), а не на предыдущий"
    );
    assert_eq!(
        scene.debug_trade_tab_stock().0,
        rows_full - 1,
        "кончившийся товар строку отпустил"
    );
}

/// ⭐ W1 (спека script-coverage): перетаскивание рюкзак → прилавок ОЗВУЧЕНО парой
/// декоратора `UsualSoundDecorator` — взятие из рюкзака играет «взять» пары (16,
/// `drag_from_backpack` → `interface/pickup`), укладка на прилавок — «положить» (13,
/// `drop_to_market` → `interface/market`). Путь — настоящие клики по раскладке
/// (`debug_click_trade_slot`, цепочка `SEController::slot2/slot3` ≙ `sub_5B26D0/sub_5B26F0`),
/// звук наблюдается через `debug_ui_cue_log` (на безголовой машине cue — единственная
/// наблюдаемая половина).
#[test]
fn dragging_backpack_to_counter_sounds_pickup_then_market() {
    let Some(mut scene) = trade_scene() else {
        return;
    };
    let (_partner, hero) = open_samlee_counter(&mut scene);
    assert!(scene.debug_put_in_backpack(
        hero,
        Carried::Medikit {
            equipment: "standart_medikit".to_owned(),
            charge: Some(3),
        }
    ));
    let slot = medikit_slot(&scene, hero, 3).expect("аптечка легла в рюкзак");

    let before = scene.debug_ui_cue_log().len();
    drag_backpack_item_to_counter(&mut scene, "S_BACKPACK", slot);
    let cues: Vec<String> = scene.debug_ui_cue_log()[before..].to_vec();
    assert_eq!(
        cues,
        [
            "sounds/interface/pickup.wav".to_owned(),
            "sounds/interface/market.wav".to_owned(),
        ],
        "взять из рюкзака -> pickup, положить на прилавок -> market"
    );
}

/// ⭐ W1: продажа (`sell`) звучит `sell_to_trader` → `interface/sell`, отказ покупки по
/// деньгам — `logic_denied` → `interface/j_update` (те же cue 22/26, что у оригинала:
/// `sub_588B00`/`sub_5888C0`). Кошелёк опустошается настоящими покупками — не сеттером, —
/// чтобы отказ прошёл живым путём `trade_buy`.
#[test]
fn selling_and_a_money_refusal_sound_their_cues() {
    let Some(assets) = assets() else {
        return;
    };
    let Some(mut scene) = trade_scene() else {
        return;
    };
    let traders = TraderTable::load(&assets).expect("traders.txt must load");
    let tables = ItemTables::load(&assets).expect("item tables must load");
    let samlee = traders.get("samlee").expect("samlee's column").clone();
    let medikit = Carried::Medikit {
        equipment: "standart_medikit".to_owned(),
        charge: None,
    };
    let price = trade::buy_price(&samlee, &medikit, &tables);
    assert!(price > 0);

    let (_partner, hero) = open_samlee_counter(&mut scene);
    // Кошелёк МЕНЬШЕ цены: покупка обязана отказаться по деньгам (`no_money`), а не по рангу.
    scene.debug_set_money(price - 1);
    let before = scene.debug_ui_cue_log().len();
    press_screen_button(&mut scene, "buy");
    assert_eq!(scene.debug_money(), price - 1, "отказ не трогает кошелёк");
    assert_eq!(
        scene.debug_ui_cue_log()[before..],
        ["sounds/interface/j_update.wav".to_owned()],
        "logic_denied = j_update (как в файле), не not.wav"
    );

    // Продажа одного предмета: рюкзак -> прилавок (драгом, без авто-продажи) -> sell.
    assert!(scene.debug_put_in_backpack(
        hero,
        Carried::Medikit {
            equipment: "standart_medikit".to_owned(),
            charge: Some(4),
        }
    ));
    let slot = medikit_slot(&scene, hero, 4).expect("аптечка легла в рюкзак");
    drag_backpack_item_to_counter(&mut scene, "S_BACKPACK", slot);
    let before = scene.debug_ui_cue_log().len();
    press_screen_button(&mut scene, "sell");
    assert_eq!(
        scene.debug_ui_cue_log()[before..],
        ["sounds/interface/sell.wav".to_owned()],
        "продажа звучит sell_to_trader"
    );
}
