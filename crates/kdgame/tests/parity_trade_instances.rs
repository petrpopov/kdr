//! KDR-147 (волна 5) — P6/D22: торговля передаёт НАСТОЯЩИЕ экземпляры.
//!
//! Контракты: `docs/audit/2026-09-10-gameplay-followup.md` §7 (D22 — «продажа удаляет товар,
//! вместо передачи торговцу») и `docs/audit/2026-09-11-recon-contracts.md` §5.1 (закрытие
//! торговли: гейт drag `5B0770`, возврат непроданного `589060`, `587CC0(None)`).
//!
//! Три приёмочных пути, все по НАСТОЯЩЕМУ уровню `china_town` и через настоящие операции
//! экрана (клик по слотам раскладки торговли, кнопки `sell`/`buy`/`back`, `Esc`):
//!
//! 1. продать частично заряженную аптечку → выкупить обратно → ТОТ ЖЕ экземпляр (заряд
//!    сохранился), деньги изменились ровно на цену туда/обратно;
//! 2. выложить на прилавок и ЗАКРЫТЬ торговлю → предметы вернулись владельцу, у торговца
//!    их НЕТ (возврат ≙ `589060` — не продажа);
//! 3. при зажатом drag (`held_item`) закрытие запрещено (`5B0770 != 0`) — и `Esc`, и
//!    кнопка `back`; вернул предмет — закрылось.
//!
//! Швы ввода — те же, что у волны 4 (`debug_inventory_layout`/`debug_click_inventory_slot`
//! из `tests/logic_*`): зеркала настоящих обработчиков, без подмены состояния.

use std::path::PathBuf;
use std::rc::Rc;

use kdgame::core::config::SystemConfig;
use kdgame::level::scene::{DebugOptions, GameScene};
use kdgame::logic::carried::Carried;
use kdgame::logic::items::ItemTables;
use kdgame::logic::slot_view::SlotLayout;
use kdgame::logic::slots::CELL_PIXELS;
use kdgame::logic::spawn::Section;
use kdgame::logic::trade::{self, TradeCategory, TraderTable};
use kdgame::shell::Assets;
use skin_ui::audio::SoundPlayer;
use skin_ui::scene::{GpuScene, SceneCtx, UiElementState, UiEvent};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use winit::keyboard::KeyCode;

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";

/// `china_town` — единственный уровень, где торговцев несколько и прилавок с товаром
/// (`samlee`: ячейка amc4 «1;0.6;1;1-2», вероятность 1) гарантированно не пуст.
const TRADE_LEVEL: &str = "china_town";

/// Зерно закреплено ЯВНО по той же причине, что и в `tests/logic_trade_screen.rs`: проверки
/// держатся на расстановке (кто стоит у прилавка), и менять её вместе с общим умолчанием
/// библиотеки нельзя.
const TRADE_SEED: u32 = 12;

const WIDTH: i32 = 1280;
const HEIGHT: i32 = 720;

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR))
}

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

/// Настоящее событие клавиши — тот же путь, каким его получает игра
/// (прецедент — `press_key` в `tests/logic_journal_screen.rs`).
fn press_key(scene: &mut GameScene, code: KeyCode) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut scene_ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    for state in [UiElementState::Pressed, UiElementState::Released] {
        scene.on_event(
            UiEvent::Key {
                code,
                state,
                repeat: false,
            },
            &mut scene_ctx,
        );
    }
}

/// Центр прямоугольника в авторских пикселях листа.
fn rect_center(rect: [i32; 4]) -> (i32, i32) {
    ((rect[0] + rect[2]) / 2, (rect[1] + rect[3]) / 2)
}

/// Прямоугольник предмета с номером слота `inventory_slot` в группе `group_name`.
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

/// Первая свободная клетка группы `group_name` — кликабельная точка «положить сюда».
/// Клетка вычисляется из АВТОРСКОГО региона так же, как её считает `Grid::pixel_to_cell`:
/// размер клетки — [`CELL_PIXELS`].
fn first_cell_center(layout: &SlotLayout, group_name: &str) -> Option<(i32, i32)> {
    let group = layout
        .groups
        .iter()
        .find(|group| group.def.name == group_name)?;
    let region = group.def.region();
    let (left, top) = (region[0], region[1]);
    // Сначала пробуем занятую предметом клетку прилавка — предмет лежит на своей, и клик
    // по её центру drop'ает рядом так же, как клик по любой точке группы: drop ищет
    // свободное место внутри группы от точки клика.
    if let Some(item) = group.items.first() {
        return Some(rect_center(item.rect));
    }
    Some((
        left + CELL_PIXELS / 2,
        top + CELL_PIXELS / 2 + CELL_PIXELS * 2,
    ))
}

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

fn click_screen_static(scene: &mut GameScene, widget: &str) {
    let rect = scene
        .debug_screen_widget_rect("TradeScreen", widget, WIDTH, HEIGHT)
        .unwrap_or_else(|| panic!("TradeScreen/{widget} есть в таблице"));
    let (x, y) = rect_center(rect);
    assert!(
        scene.debug_screen_click(x, y, WIDTH, HEIGHT),
        "клик по {widget} ({x},{y}) съеден интерфейсом"
    );
    // ⭐ KDR-147 J2 (P2/K-3): статики действуют на ОТПУСКАНИИ (`sub_4BD3E0` фаза 3) —
    // вкладки торговли в том числе.
    scene.debug_screen_release(x, y, WIDTH, HEIGHT);
}

/// Прилавок с товаром — Сам Ли: у первого посаженного торговца (`toru`) все ячейки с
/// вероятностью 0, прилавок открылся бы пустым (см. док-тест KDR-105 в
/// `tests/logic_trade_screen.rs`). Боец телепортируется НА соседнюю с прилавком клетку
/// (та же геометрия двора, что в `walking_up_to_a_trader_opens_the_screen_on_that_very_trader`:
/// двор отрезан запертой дверью, живой игрок входит в него прежде торговли), и потому
/// попадает в список `RadiusHeroScroller` — выделение и есть владелец выкладываемого.
fn open_trade_with_samlee(scene: &mut GameScene) -> (usize, usize) {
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
    // Драг и обратная укладка ходят через очки хода; вне боя их хватает с запасом.
    scene.debug_set_current_mp(hero, 100);
    scene.debug_open_trade_with(partner);
    assert_eq!(scene.debug_trade_partner(), Some(partner));
    assert!(
        scene.debug_trade_heroes().contains(&hero),
        "телепортированный к прилавку боец обязан попасть в RadiusHeroScroller"
    );
    (partner, hero)
}

/// Номер слота аптечки в инвентаре героя (все заряды разные — находятся по заряду).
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

/// Все заряды аптечек в рюкзаке героя, по возрастанию.
fn medikit_charges(scene: &GameScene, hero: usize) -> Vec<i32> {
    let mut charges: Vec<i32> = scene
        .body(hero)
        .inventory
        .iter_items()
        .filter_map(|(_, item)| match item {
            Carried::Medikit { charge, .. } => *charge,
            _ => None,
        })
        .collect();
    charges.sort_unstable();
    charges
}

/// Положить предмет из рюкзака на прилавок НАСТОЯЩИМ путём: клик по его клетке в раскладке
/// торговли (взять), клик по прилавку (положить).
fn drag_backpack_item_to_counter(scene: &mut GameScene, group_name: &str, slot: usize) {
    let take_point = {
        let layout = scene
            .debug_trade_layout()
            .expect("экран торговли открыт -- раскладка есть");
        let rect = item_rect(&layout, group_name, slot).expect("предмет лежит в группе");
        rect_center(rect)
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
    assert!(
        scene.debug_held_description().is_none(),
        "после клика по прилавку курсор пуст"
    );
}

fn samlee_info(assets: &Assets) -> (TraderTable, ItemTables, Carried) {
    let traders = TraderTable::load(assets).expect("traders.txt must load");
    let tables = ItemTables::load(assets).expect("item tables must load");
    let medikit = Carried::Medikit {
        equipment: "standart_medikit".to_owned(),
        charge: Some(17),
    };
    (traders, tables, medikit)
}

/// **Приёмка п.1 (D22/`sub_588B00`):** продать частично заряженную аптечку → выкупить
/// обратно → вернулся ТОТ ЖЕ экземпляр (заряд 17 сохранился через прилавок И через полку
/// торговца), а кошелёк изменился ровно на «цена продажи − цена покупки» этого же товара.
#[test]
fn selling_then_buying_back_keeps_the_instance_and_the_exact_money_round_trip() {
    let Some(mut scene) = trade_scene() else {
        return;
    };
    let assets = Rc::new(Assets::new(game_dir()));
    let (traders, tables, medikit) = samlee_info(&assets);
    let samlee = traders.get("samlee").expect("samlee's column").clone();

    let (partner, hero) = open_trade_with_samlee(&mut scene);
    let stock_before = scene.debug_trader_stock_descriptions(partner);
    let owned_before = stock_before
        .iter()
        .filter(|name| name.as_str() == "standart_medikit")
        .count();
    assert!(
        scene.debug_put_in_backpack(hero, medikit.clone()),
        "рюкзак принимает аптечку"
    );
    scene.debug_set_money(1_000_000);
    let purse0 = scene.debug_money();

    let sell_slot = medikit_slot(&scene, hero, 17).expect("аптечка в рюкзаке");
    drag_backpack_item_to_counter(&mut scene, "S_BACKPACK", sell_slot);
    assert_eq!(
        scene.debug_trade_counter_descriptions(),
        vec!["standart_medikit".to_owned()],
        "аптечка легла на прилавок"
    );

    // Продажа — кнопкой `sell`, настоящим путём виджета.
    press_screen_button(&mut scene, "sell");
    let expected_sell = trade::sell_price(&samlee, &medikit, &tables);
    assert!(
        expected_sell > 0,
        "шипнутая цена аптечки положительна, иначе проверка денег пуста"
    );
    assert_eq!(
        scene.debug_money(),
        purse0 + expected_sell,
        "кошелёк вырос ровно на цену продажи"
    );
    assert!(
        scene.debug_trade_counter_descriptions().is_empty(),
        "прилавок пуст: предметы ушли торговцу"
    );
    let owned_after_sell = scene
        .debug_trader_stock_descriptions(partner)
        .iter()
        .filter(|name| name.as_str() == "standart_medikit")
        .count();
    assert_eq!(
        owned_after_sell,
        owned_before + 1,
        "у торговца прибыло: проданный экземпляр ЛЕЖИТ в его хранилище, а не исчез \
         (D22: counter.clear() + счётчик по имени — прежний дефект порта)"
    );

    // Выкуп ТОГО ЖЕ экземпляра: вкладка `equip` (аптечка — Medikit).
    //
    // ⭐ Товарная модель списка покупки (2026-09-22, сверка с `sub_513BF0`): строка списка —
    // РАЗЛИЧНЫЙ товар, поэтому продаённая аптечка НЕ делает отдельной строки — она сидит в
    // `quantity` строки standart_medikit, и один шаг листания больше не guarantees попадание
    // на неё. Листанием `down_buy` доходим до этой строки; сам КОНТРАКТ ниже не тронут —
    // выкуп возвращает ИМЕННО продаённый экземпляр (заряд 17).
    click_screen_static(&mut scene, "equip");
    let tab_len = scene.debug_trade_tab_stock().0;
    assert!(tab_len >= 1, "вкладка equip полки торговца непуста");
    // `down_buy` — «Предыдущий предмет»: листаем, пока выделение не встанет на
    // standart_medikit (продаённые экземпляры — в её `quantity`).
    for _ in 0..tab_len {
        if scene.debug_trade_selected_description().as_deref() == Some("standart_medikit") {
            break;
        }
        press_screen_button(&mut scene, "down_buy");
    }
    assert_eq!(
        scene.debug_trade_selected_description().as_deref(),
        Some("standart_medikit"),
        "строка standart_medikit на вкладке equip — продаённая аптечка в её quantity"
    );
    press_screen_button(&mut scene, "buy");

    let expected_buy = trade::buy_price(&samlee, &medikit, &tables);
    assert!(
        expected_buy > 0,
        "шипнутая цена покупки положительна, иначе проверка денег пуста"
    );
    assert_eq!(
        scene.debug_money(),
        purse0 + expected_sell - expected_buy,
        "круг «продал → выкупил тот же экземпляр» стоит ровно (продажа − покупка)"
    );
    assert_eq!(
        medikit_charges(&scene, hero),
        vec![17],
        "у покупателя ТОТ ЖЕ экземпляр: заряд 17 пережил прилавок и полку торговца \
         (пересоздание из имени вернуло бы заводскую аптечку, у неё заряд иной)"
    );
    let owned_after_buy = scene
        .debug_trader_stock_descriptions(partner)
        .iter()
        .filter(|name| name.as_str() == "standart_medikit")
        .count();
    assert_eq!(
        owned_after_buy, owned_before,
        "полка торговца опустела ровно на проданный-выкупленный экземпляр"
    );
    assert_eq!(scene.debug_trade_partner(), Some(partner));
}

/// **Приёмка п.2 (`589060`):** выложить на прилавок и закрыть торговлю — предметы вернулись
/// ВЛАДЕЛЬЦУ исходными экземплярами, у торговца их НЕТ, прилавок пуст. Возврат — не продажа:
/// кошелёк не двигается.
#[test]
fn closing_the_trade_returns_unsold_goods_to_their_owner() {
    let Some(mut scene) = trade_scene() else {
        return;
    };
    let (partner, hero) = open_trade_with_samlee(&mut scene);
    let trader_stock_before = scene.debug_trader_stock_descriptions(partner);
    assert!(scene.debug_put_in_backpack(
        hero,
        Carried::Medikit {
            equipment: "standart_medikit".to_owned(),
            charge: Some(5),
        }
    ));
    assert!(scene.debug_put_in_backpack(
        hero,
        Carried::Medikit {
            equipment: "standart_medikit".to_owned(),
            charge: Some(11),
        }
    ));
    let purse_before = scene.debug_money();

    let first = medikit_slot(&scene, hero, 5).expect("аптечка 5 в рюкзаке");
    drag_backpack_item_to_counter(&mut scene, "S_BACKPACK", first);
    let second = medikit_slot(&scene, hero, 11).expect("аптечка 11 в рюкзаке");
    drag_backpack_item_to_counter(&mut scene, "S_BACKPACK", second);
    assert_eq!(scene.debug_trade_counter_descriptions().len(), 2);

    // Закрытие — `Esc`, настоящий каскад отмен. Возврат срабатывает и на `back`; оба пути
    // гейтит один `open_screen(None)`.
    press_key(&mut scene, KeyCode::Escape);
    assert_eq!(scene.current_screen(), None, "экран закрылся");

    assert_eq!(
        medikit_charges(&scene, hero),
        vec![5, 11],
        "оба экземпляра вернулись владельцу СВОИМИ зарядами"
    );
    assert!(
        scene.debug_trade_counter_descriptions().is_empty(),
        "прилавок очищен после возврата"
    );
    assert_eq!(
        scene.debug_trader_stock_descriptions(partner),
        trader_stock_before,
        "у торговца НЕПРОДАННОГО нет (589060 — это НЕ продажа)"
    );
    assert_eq!(
        scene.debug_money(),
        purse_before,
        "возврат непроданного кошелёк не трогает"
    );
    assert_eq!(
        scene.debug_trade_partner(),
        None,
        "587CC0(None): партнёр забыт"
    );
}

/// **Приёмка п.3 (`5B0770`):** при предмете на курсоре закрыть торговлю нельзя — ни `Esc`,
/// ни кнопка `back`. Вернул предмет — закрывается.
#[test]
fn an_active_drag_blocks_closing_the_trade_screen() {
    let Some(mut scene) = trade_scene() else {
        return;
    };
    let (_partner, hero) = open_trade_with_samlee(&mut scene);
    assert!(scene.debug_put_in_backpack(
        hero,
        Carried::Medikit {
            equipment: "standart_medikit".to_owned(),
            charge: Some(3),
        }
    ));

    let slot = medikit_slot(&scene, hero, 3).expect("аптечка в рюкзаке");
    let take_point = {
        let layout = scene.debug_trade_layout().expect("раскладка торговли");
        let rect = item_rect(&layout, "S_BACKPACK", slot).expect("аптечка в рюкзаке");
        rect_center(rect)
    };
    scene.debug_click_trade_slot(take_point.0, take_point.1);
    assert_eq!(
        scene.debug_held_description().as_deref(),
        Some("standart_medikit"),
        "drag начат: предмет на курсоре"
    );

    // `Esc` (587BA0): гейт `5B0770 != 0` — выход запрещён.
    press_key(&mut scene, KeyCode::Escape);
    assert_eq!(
        scene.current_screen(),
        Some("TradeScreen"),
        "Esc при активном drag торговлю не закрывает"
    );

    // Кнопка `back` (587B70): тот же гейт.
    press_screen_button(&mut scene, "back");
    assert_eq!(
        scene.current_screen(),
        Some("TradeScreen"),
        "back при активном drag торговлю не закрывает"
    );

    // Вернул предмет на прилавок (курсор пуст) — теперь закрытие разрешено.
    let drop_point = {
        let layout = scene.debug_trade_layout().expect("раскладка торговли");
        first_cell_center(&layout, "S_TRADE").expect("у прилавка есть клетки")
    };
    scene.debug_click_trade_slot(drop_point.0, drop_point.1);
    assert!(scene.debug_held_description().is_none(), "drag закончен");

    press_key(&mut scene, KeyCode::Escape);
    assert_eq!(
        scene.current_screen(),
        None,
        "без drag Esc закрывает торговлю"
    );
    // Предмет, снятый с прилавка в момент закрытия, вернулся владельцу — не остался на
    // курсоре и не пропал.
    assert_eq!(
        medikit_charges(&scene, hero),
        vec![3],
        "снятый с прилавка предмет вернулся владельцу вместе с остальным непроданным"
    );
}

/// Мутационная страховка вкладки: аптечка обязана быть `Medikit`-категорией, то есть
/// попадать на вкладку `equip` — иначе тест 1 листал бы пустую вкладку и мимо выкупа.
#[test]
fn a_medikit_is_an_equip_tab_category() {
    assert_eq!(
        TradeCategory::of_carried(&Carried::Medikit {
            equipment: "standart_medikit".to_owned(),
            charge: Some(17),
        }),
        Some(TradeCategory::Medikit)
    );
}

struct SilentPlayer;
impl SoundPlayer for SilentPlayer {
    fn play_oneshot(&self, _path: &std::path::Path) {}
}
