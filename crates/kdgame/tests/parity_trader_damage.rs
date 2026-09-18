//! KDR-138 / баг28 (+ KDR-147): торговца МОЖНО ранить и убить — Ctrl-огонь и гранаты.
//!
//! Симптом владельца (живой прогон 2026-09-18): Ctrl-клик по торговцу (`toru`/`samlee`/
//! `doshi`, `Scripts/Spawn/china_town.txt`, секция `traders`) даёт прицельный курсор, но
//! выстрел не делается вовсе — ни разворота, ни анимации, ни расхода патронов; граната
//! рядом ломает деревянное, но торговцу урона не приносит.
//!
//! Диагноз: тела секции `traders` строились с `health: None` («пула нет»), и ВСЕ три
//! пути урона молча отказывали на одном и том же вопросе:
//!
//! * `GameScene::fire_between` — `let Some(health) = target_body.health else { return
//!   false }` (гейт фабрики выстрела): выстрел отказывает ДО очереди активности, поэтому
//!   ни анимации, ни расхода;
//! * `apply_bullet_arrival` — `let Some(health) = ... else { return }` (прилёт пули);
//! * `detonate_grenade` — фильтр жертв взрыва `placement.health.is_some()`.
//!
//! В оригинале смерть торговца — штатная операция: у движка есть `TraderDeathStrategy`
//! (`sub_5823E0`, фабрика `sub_5806C0`, код вида 1), и квесты требуют убивать торговцев
//! (`_syndicate.act`: `task : dead(motty) dead(dinara)`; `_samlee.act`:
//! `samlee___5a_kill = on_kill(toru)`). HP торговца движок ниоткуда не читает (в
//! `traders.txt` колонки здоровья нет вовсе, в `people.txt` торговцев нет, а контекст
//! торговца — `TraderContext`, 0x44 байта без блока характеристик человека) — значение
//! пула в порту назначено решением порта, см. `TRADER_HEALTH` в `level::scene`.
//!
//! Карта — настоящий `china_town`, единственная шипнутая расстановка с секцией
//! `traders` (`#58 toru` @3855, `#59 samlee` @4917, `#60 doshi` @5028). Тесты идут теми
//! же дверями, что и игра: кликовый огонь — через `debug_fire_at_cursor` (та функция,
//! куда ведёт рука `CursorManager::Attack` из `handle_tactical_click`, при пиннинге пика
//! [`GameScene::debug_set_cursor_body`] и выделения теми же швами), граната — через
//! `debug_throw_between` (та же, что клавиша `V` и ИИ).

use std::path::PathBuf;
use std::rc::Rc;

use kdgame::core::config::SystemConfig;
use kdgame::level::scene::{DebugOptions, GameScene};
use kdgame::logic::carried;
use kdgame::logic::grid::EDGES;
use kdgame::logic::hex::neighbour;
use kdgame::logic::items::ItemTables;
use kdgame::logic::pol::runtime::{self, PolRuntime};
use kdgame::logic::str_res::{format1, StringTable};
use kdgame::shell::Assets;

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"))
}

fn corpus_available(base: &std::path::Path) -> bool {
    let there = base
        .join("Data_unpacked/kdr_maps/Maps/china_town.mllev")
        .is_file();
    assert!(
        there || std::env::var_os("KDR_GAME_DIR").is_none(),
        "KDR_GAME_DIR указывает на {base:?}, а там нет Maps/china_town.mllev"
    );
    there
}

/// Чистый `china_town` с `-possess-any`: настоящий уровень с секцией `traders`;
/// выделение охранника тестом делается швом [`GameScene::debug_select`], а он спрашивает
/// гейт выделения. Вступительные акты не играются — тот же приём, что у
/// `parity_message_feed_deaths`.
fn load() -> Option<GameScene> {
    let base = game_dir();
    if !corpus_available(&base) {
        return None;
    }
    runtime::install(PolRuntime::from_sources(Vec::new()));
    kdgame::logic::campaign::reset();
    kdgame::logic::squad::roster::reset();
    kdgame::logic::rng::pin_seed(Some(0x1e7e_1e7e));
    let assets = Rc::new(Assets::new(base));
    let options = DebugOptions {
        possess_any: true,
        ..DebugOptions::default()
    };
    GameScene::load_debug(assets, "china_town", &options, &SystemConfig::default()).ok()
}

/// Шипнутая таблица строк — та же, из которой сцена собирает тексты ленты.
fn shipped_str_res() -> StringTable {
    let bytes =
        std::fs::read(game_dir().join("Data_unpacked/kdr_scripts/Scripts/Logic/str_res.txt"))
            .expect("str_res.txt в корпусе");
    StringTable::parse("str_res.txt", &bytes).expect("шипнутый str_res читается")
}

/// Торговец секции `traders` по `sys_name` (`toru`/`samlee`/`doshi`).
fn trader(scene: &GameScene, sys_name: &str) -> usize {
    scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == sys_name)
        .map(|(number, _)| number)
        .unwrap_or_else(|| panic!("на china_town стоит торговец {sys_name} секции traders"))
}

/// Стрелец: первый `guard` охраны торговой коалиции. Расстановка детерминирована
/// (`pin_seed`), у охранника в руках ствол с патронами — та же пара, которую фабрика
/// выстрела принимает у ИИ (проверено перебором фабрики по всей расстановке).
fn shooter(scene: &GameScene) -> usize {
    scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "guard")
        .map(|(number, _)| number)
        .expect("на china_town стоит охранник")
}

/// Мировые координаты клетки.
fn center_of(scene: &GameScene, hex: usize) -> [f32; 3] {
    scene
        .debug_grid()
        .and_then(|grid| grid.hexes.get(hex).map(|cell| cell.center))
        .unwrap_or_else(|| panic!("в сетке есть клетка {hex}"))
}

/// Сосед клетки, если тот есть в сетке.
fn neighbour_of(scene: &GameScene, hex: usize, dir: usize) -> Option<usize> {
    let grid = scene.debug_grid()?;
    let (x, y) = grid.coords(hex)?;
    let (nx, ny) = neighbour(x, y, dir)?;
    grid.index(nx, ny)
}

/// Поставить тело на соседнюю с `hex` клетку — первую существующую по часовой.
fn teleport_neighbor(scene: &mut GameScene, body: usize, hex: usize) {
    for dir in 0..EDGES {
        if let Some(spot) = neighbour_of(scene, hex, dir) {
            assert!(
                scene.debug_teleport_body(body, spot),
                "тело {body} телепортируется на клетку {spot}"
            );
            return;
        }
    }
    panic!("у клетки {hex} нет ни одного соседа в сетке");
}

/// Записать стрельцу детерминированный магазин и ответить, сколько было до того.
fn set_rounds(scene: &mut GameScene, body: usize, tables: &ItemTables, count: i32) -> Option<i32> {
    let placement = scene.body_mut(body);
    let (slot, was) = carried::armed_slot(&placement.inventory, tables)?;
    assert!(carried::set_rounds(&mut placement.inventory, slot, count));
    was
}

/// Сколько патронов в магазине стрельца сейчас.
fn rounds_now(scene: &GameScene, body: usize, tables: &ItemTables) -> Option<i32> {
    let placement = scene.body(body);
    carried::armed_slot(&placement.inventory, tables).and_then(|(_, rounds)| rounds)
}

/// Разрушаемый объект по имени: `(kind, hitpoints, hex, destroyed)`.
fn destructible(scene: &GameScene, name: &str) -> (String, i32, usize, bool) {
    scene
        .debug_destructibles()
        .into_iter()
        .find(|(object, ..)| object == name)
        .map(|(_, kind, hp, hex, destroyed)| (kind, hp, hex, destroyed))
        .unwrap_or_else(|| panic!("на china_town стоит разрушаемый {name}"))
}

/// ⭐ **Ctrl-огонь по торговцу через настоящий кликовый путь: выстрел СОСТОЯЛСЯ.**
///
/// `[ДАН]` `Scripts/Spawn/china_town.txt` секция `traders`: `toru` стоит на своей клетке
/// магазина. Охранник выделен, пик пришпилен к торговцу — и рука `CursorManager::Attack`
/// (`fire_at_cursor`, `sub_568EB0`) обязана начать выстрел: фабрика принимает (магазин
/// полон, линия огня чиста, у цели ЕСТЬ пул), пуля летит, HP торговца падает, патроны
/// потрачены — на промахе и попадании одинаково (`sub_5BA800` списывает после выстрела).
#[test]
fn ctrl_click_fire_wounds_the_trader() {
    let Some(mut scene) = load() else {
        return;
    };
    let tables = Rc::new(ItemTables::load(&Assets::new(game_dir())).expect("таблицы предметов"));

    let toru = trader(&scene, "toru");
    let shooter = shooter(&scene);
    // ⭐ Контракт правки: у торговца секции `traders` ЕСТЬ пул HP — то, отсутствие чего
    // заставляло все три пути урона молча отказывать.
    let pool = scene.body(toru).health.expect("у toru есть пул HP");
    assert!(pool.max > 0, "пул торговца ненулевой: {pool:?}");

    // Стрелец — вплотную: точность в потолок (при p == 1.0 `sub_5BDF90` кубик не бросает,
    // попадание достоверно), магазин детерминированный, цена покрывается очками хода.
    scene.body_mut(shooter).current_mp = Some(500);
    scene.body_mut(shooter).accuracy = Some(999.0);
    // Охранник стоит с заряженным `macr4` — записываем детерминированный магазин.
    assert_eq!(
        set_rounds(&mut scene, shooter, &tables, 10),
        Some(10),
        "у охранника в руках оружие с магазином"
    );
    let loaded = rounds_now(&scene, shooter, &tables);
    assert_eq!(loaded, Some(10), "магазин полон перед стрельбой");

    // Соседние клетки перебором: у какой линия огня чиста, оттуда и стреляем. Отказы
    // выстрела ГСЧ не касаются (фабрика с нулём пуль ничего не draws), поэтому перебор
    // детерминирован.
    let toru_hex = scene.body(toru).hex;
    let mut started = false;
    for dir in 0..EDGES {
        let Some(spot) = neighbour_of(&scene, toru_hex, dir) else {
            continue;
        };
        assert!(scene.debug_teleport_body(shooter, spot));
        assert!(scene.debug_select(shooter), "охранник выделен");
        scene.debug_set_cursor_body(Some(toru));
        if scene.debug_fire_at_cursor() {
            started = true;
            break;
        }
    }
    assert!(
        started,
        "Ctrl-огонь по торговцу обязан начать выстрел; до правки фабрика отказывала \
         на «has no HP pool to shoot at» с любой клетки"
    );
    scene.debug_finish_shot();

    let after = scene.body(toru).health.expect("пул не исчезает у живого");
    assert!(
        after.current < pool.current || scene.is_gone(toru),
        "HP торговца должен упасть после выстрела (или тело уйти): {} -> {after:?}",
        pool.current
    );
    let spent = rounds_now(&scene, shooter, &tables).map(|now| loaded.unwrap_or(10) - now);
    assert!(
        spent.is_some_and(|spent| spent > 0),
        "выстрел тратит патроны"
    );
}

/// ⭐ **Граната вплотную к торговцу: торговцу больно, деревянное ломается.**
///
/// Тот же взрыв, два утверждения — ровно симптом владельца наоборот. Торговец ставится за
/// соседний деревянный прилавок (`counter_02`, `CrushType::Wood` — мебель того же
/// квартала), граната летит В ПРИЛАВОК: объект на нулевой дистанции получает полный урон
/// и ломается (`sub_430BD0` фаза 1, обратный куб расстояния), а торговец в соседней
/// клетке получает свою долю по живой кривой затухания (`body_falloff`).
#[test]
fn a_grenade_beside_the_trader_hurts_him_and_breaks_wood() {
    let Some(mut scene) = load() else {
        return;
    };
    let (kind, counter_hp, counter_hex, was_destroyed) = destructible(&scene, "counter_02");
    assert_eq!(kind, "Wood", "предусловие: прилавок деревянный");
    assert!(counter_hp > 0, "у прилавка ненулевая прочность");
    assert!(!was_destroyed, "предусловие: прилавок цел");

    let toru = trader(&scene, "toru");
    let shooter = shooter(&scene);
    let pool = scene.body(toru).health.expect("у toru есть пул HP");

    // Торговец — за прилавок (соседняя клетка), стрелец — с другой стороны.
    teleport_neighbor(&mut scene, toru, counter_hex);
    teleport_neighbor(&mut scene, shooter, counter_hex);
    {
        let body = scene.body_mut(shooter);
        body.current_mp = Some(500);
        body.strength = Some(90);
        body.dexterity = Some(90);
    }
    assert!(
        scene.debug_arm_grenade(shooter, "army_grenade"),
        "граната легла в руку"
    );
    let aim = center_of(&scene, counter_hex);
    assert!(
        scene.debug_throw_between(shooter, aim),
        "бросок в прилавок состоялся"
    );
    scene.debug_finish_throw();
    assert!(
        scene.debug_last_blast_point().is_some(),
        "граната детонировала"
    );

    let after = scene.body(toru).health.expect("пул не исчезает у живого");
    assert!(
        after.current < pool.current || scene.is_gone(toru),
        "торговец в радиусе взрыва теряет HP: {} -> {after:?}",
        pool.current
    );
    let (.., counter_destroyed) = destructible(&scene, "counter_02");
    assert!(
        counter_destroyed,
        "деревянный прилавок от того же взрыва ломается"
    );
}

/// ⭐ **Смерть торговца настоящая: тело ушло, в ленте — `lgc_death`.**
///
/// `on_kill(toru)` в `_samlee.act` и `dead(motty)` в `_syndicate.act` существуют только
/// потому, что смерть торговца — штатное событие: стратегия `TraderDeathStrategy`
/// (`sub_5823E0`) снимает тело с карты без трупа. Ожидаемая строка собирается из
/// шипнутого `str_res.txt` тем же `format1`, каким её собирает сцена.
#[test]
fn a_traders_death_is_real_and_reaches_the_message_feed() {
    let Some(mut scene) = load() else {
        return;
    };
    let strings = shipped_str_res();
    let toru = trader(&scene, "toru");
    let shooter = shooter(&scene);
    let expected = format1(
        strings.get("lgc_death"),
        &scene.body(toru).display_name.clone(),
    );

    let toru_hex = scene.body(toru).hex;
    teleport_neighbor(&mut scene, shooter, toru_hex);
    scene.body_mut(shooter).current_mp = Some(5000);
    scene.body_mut(shooter).accuracy = Some(999.0);
    let tables = Rc::new(ItemTables::load(&Assets::new(game_dir())).expect("таблицы предметов"));
    assert_eq!(
        set_rounds(&mut scene, shooter, &tables, 99),
        Some(10),
        "у охранника в руках оружие с магазином"
    );

    // Фабрика выстрела — та же дверь, что Ctrl-клик и ИИ (`sub_5AE2E0`): пули летят,
    // пока торговец не упадёт (пул конечен, попадания достоверные).
    let mut fired = 0;
    while !scene.is_gone(toru) && fired < 30 {
        if !scene.debug_fire_between(shooter, toru) {
            break;
        }
        scene.debug_finish_shot();
        fired += 1;
    }
    assert!(
        scene.is_gone(toru),
        "торговец с конечным пулом обязан умереть от огня ({fired} выстрелов)"
    );
    let messages = scene.debug_messages();
    assert!(
        messages.iter().any(|line| *line == expected),
        "в ленте нет lgc_death по торговцу ({expected:?}); лента: {messages:?}"
    );
}
