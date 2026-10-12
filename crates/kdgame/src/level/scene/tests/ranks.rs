//! Звания «Власти Закона» (`docs/power-of-law-ranks.md`): `add_rank` из скрипта повышает звание
//! тела, лента сообщает об этом, окна инвентаря и торговли показывают имя звания, звание едет в
//! сейв. На данных «Кода Доступа: Рай» механика та же, но таблица званий пуста — показ остаётся
//! пустым.
//!
//! Данные ВЗ берутся из `KDR_STOCK_DIR` (умолчание `/Volumes/T7/Games/PowerOfLawMissions`); нет
//! каталога — тест ВЗ пропускается с сообщением (ВЗ на машине может не быть, это не «нет игры»).

use super::*;
use crate::logic::ranks::{RankTable, ADD_RANK_MESSAGE_KEY};

/// Каталог ВЗ или `None` (с сообщением в лог): по таблице званий и паку данных.
fn power_of_law_dir() -> Option<std::path::PathBuf> {
    let dir = crate::test_support::paths::stock_dir();
    let present = dir.join("Data").is_dir() && dir.join("PoLmis").is_dir();
    if !present {
        eprintln!("нет данных «Власти Закона» в {dir:?} — тест пропущен (KDR_STOCK_DIR)");
        return None;
    }
    Some(dir)
}

/// Кампания из одного триггера: `add_rank(<кто>)` на первом кадре карты `level`.
fn install_add_rank_once(level: &str, who: &str) {
    crate::logic::pol::runtime::reset();
    crate::logic::campaign::reset();
    crate::logic::squad::roster::reset();
    crate::logic::hero_records::reset();
    crate::logic::pol::runtime::install(crate::logic::pol::runtime::PolRuntime::from_sources(
        vec![(
            "rank.act".to_owned(),
            format!("strigger promote = context({level}) : add_rank({who}).\n").into_bytes(),
        )],
    ));
}

fn load_level(base: std::path::PathBuf, name: &str) -> GameScene {
    pin_level_rng(name);
    GameScene::load(Rc::new(Assets::new(base)), name)
        .unwrap_or_else(|error| panic!("{name} must load: {error}"))
}

fn widget_text(scene: &GameScene, screen: &str, name: &str) -> String {
    let screen = &scene.ui.in_game_screens[screen];
    match &screen.widget(name).expect("виджет объявлен в таблице").body {
        crate::logic::interface::Body::Text(style) => style.text.clone(),
        other => panic!("{name} ожидался текстом, а он {other:?}"),
    }
}

/// Кадры, пока у тела `index` звание не станет иным, чем `before`; ответ — сколько кадров прошло.
fn tick_until_rank_changes(scene: &mut GameScene, index: usize, before: i32) -> Option<usize> {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    for frame in 0..200 {
        if scene.body(index).rank != before {
            return Some(frame);
        }
        scene.tick(Duration::from_millis(50), &mut ctx);
    }
    None
}

/// ВЗ, `pd_5floor`: стартовое звание игрока — колонка `rank` его строки `people.txt` (`sub_511DF0`,
/// `{ДИЗ 0x511E0F}`), лист персонажа и окно торговли пишут ИМЯ звания из `scripts/ranks.txt`;
/// `add_rank(player)` из скрипта поднимает звание на одно (`sub_514510`), лента получает
/// `pol_add_rank` с именем, показ меняется, звание переживает сейв и загрузку.
/// Без глагола звание не растёт; без показа виджет остаётся `Hero Rank`; без сейва — стартовое.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn power_of_law_add_rank_raises_the_player_shows_the_rank_name_and_survives_a_save() {
    let Some(base) = power_of_law_dir() else {
        return;
    };
    let assets = Assets::new(base.clone());
    let table = RankTable::load(&assets)
        .expect("у ВЗ есть scripts/ranks.txt")
        .expect("таблица званий ВЗ разбирается");
    let people = crate::logic::people::PeopleTables::load(&assets).expect("people.txt ВЗ");
    let start_rank = people.people["player"].rank;
    assert!(
        !table.name(start_rank).is_empty() && !table.name(start_rank + 1).is_empty(),
        "у ВЗ звания названы — иначе тест ничего не меряет"
    );

    install_add_rank_once("pd_5floor", "player");
    let mut scene = load_level(base.clone(), "pd_5floor");
    let player = scene.player_body().expect("на pd_5floor есть игрок");
    assert_eq!(
        scene.body(player).rank,
        start_rank,
        "стартовое звание — колонка people.txt"
    );

    // Показ ДО повышения: снимок до первого кадра (триггер ещё не сработал).
    scene.world.selected = Some(player);
    scene.sync_in_game_screens();
    assert_eq!(
        widget_text(&scene, "InventoryScreen", "hero_rank"),
        table.name(start_rank)
    );
    assert_eq!(
        widget_text(&scene, "TradeScreen", "hero_rank"),
        table.name(start_rank)
    );

    let lines_before = scene.messages.lines.len();
    assert!(
        tick_until_rank_changes(&mut scene, player, start_rank).is_some(),
        "add_rank(player) из скрипта не поднял звание"
    );
    let promoted = table.promote(start_rank);
    assert_eq!(scene.body(player).rank, promoted);
    let want = scene.level.strings.get(ADD_RANK_MESSAGE_KEY).replacen(
        "%s",
        &scene.shown_body_name(player),
        1,
    );
    assert!(
        scene.messages.lines[lines_before..].contains(&want),
        "в ленте нет строки повышения {want:?}: {:?}",
        &scene.messages.lines[lines_before..]
    );
    scene.world.selected = Some(player);
    scene.sync_in_game_screens();
    assert_eq!(
        widget_text(&scene, "InventoryScreen", "hero_rank"),
        table.name(promoted)
    );

    // Сейв → JSON → загрузка: звание едет телом куска `entities`.
    let save = scene.snapshot().expect("сейв снимается");
    let bytes = crate::logic::saves::to_json(&save).expect("сейв пишется");
    let save = crate::logic::saves::from_bytes(&bytes).expect("сейв читается");
    let restored = GameScene::open(
        Rc::new(Assets::new(base)),
        LoadRequest::new(LevelSource::Save(&save))
            .config(&SystemConfig::default())
            .progress(&mut ignore_load_progress),
    )
    .expect("сейв открывается");
    let player = restored.player_body().expect("игрок после загрузки");
    assert_eq!(restored.body(player).rank, promoted, "звание пережило сейв");
}

/// Предел таблицы: `add_rank` у тела на последнем звании ничего не меняет и в ленту не пишет
/// (`sub_514510`: `cmovge`, затем `cmp edi, [eax]; je` — без изменения ни события, ни строки).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn power_of_law_add_rank_stops_at_the_last_rank_silently() {
    let Some(base) = power_of_law_dir() else {
        return;
    };
    install_add_rank_once("pd_5floor", "nobody_at_all");
    let mut scene = load_level(base, "pd_5floor");
    let player = scene.player_body().expect("игрок");
    let last = i32::try_from(scene.rank_table().expect("таблица").len()).unwrap() - 1;
    scene.body_mut(player).rank = last;
    let lines_before = scene.messages.lines.len();
    assert_eq!(scene.promote_rank("player"), None);
    assert_eq!(scene.body(player).rank, last);
    assert_eq!(
        scene.messages.lines.len(),
        lines_before,
        "без повышения ленты нет"
    );
    assert_eq!(
        scene.promote_rank("nobody_at_all"),
        None,
        "нет тела — ничего"
    );
}

/// Герой, ушедший с карты и поставленный заново (`disappear` → `spawnz`), возвращается со своим
/// званием: запись героя несёт `+0x44` (`sub_57C640`), блок A берёт его обратно (`{ДИЗ 0x511EA6}`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_hero_record_keeps_the_rank() {
    let mut placement = scene_free_placement();
    placement.rank = 7;
    let record = crate::logic::hero_records::HeroRecord::capture(&placement);
    assert_eq!(record.rank, Some(7));
    let mut fresh = scene_free_placement();
    fresh.rank = 2;
    record.restore_stats(&mut fresh);
    assert_eq!(fresh.rank, 7);
    let old = crate::logic::hero_records::HeroRecord {
        rank: None,
        ..record
    };
    let mut fresh = scene_free_placement();
    fresh.rank = 2;
    old.restore_stats(&mut fresh);
    assert_eq!(
        fresh.rank, 2,
        "запись старого сейва без звания оставляет звание строки"
    );
}

/// Тело `h_house` как образец записи: тест про запись героя не зависит от карты, но строить
/// `PopulationPlacement` вручную — сотня полей.
fn scene_free_placement() -> crate::logic::placement::PopulationPlacement {
    let scene = real_h_house();
    let player = scene.player_body().expect("игрок h_house");
    scene.body(player).clone()
}

/// КДР (`h_house`): у ремастера одиннадцать званий без имён и все `rank`/`min_rank` нули {ДАН}.
/// Глагол работает как в оригинале (звание растёт, лента сообщает — строка `pol_add_rank` у КДР
/// есть), а показ остаётся пустым: виджет `hero_rank` у КДР нулевого размера и получает пустую
/// строку. Гейты звания (торговля, вербовка) на данных КДР не срабатывают никогда.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn kdr_add_rank_works_but_shows_nothing() {
    install_add_rank_once("h_house", "player");
    let mut scene = real_h_house();
    let table = scene
        .rank_table()
        .cloned()
        .expect("у КДР есть scripts/ranks.txt");
    let player = scene.player_body().expect("игрок h_house");
    let start = scene.body(player).rank;
    assert!(
        (0..i32::try_from(table.len()).unwrap()).all(|rank| table.name(rank).is_empty()),
        "у КДР звания без имён {{ДАН}}"
    );
    assert!(tick_until_rank_changes(&mut scene, player, start).is_some());
    assert_eq!(scene.body(player).rank, table.promote(start));
    scene.world.selected = Some(player);
    scene.sync_in_game_screens();
    assert_eq!(widget_text(&scene, "InventoryScreen", "hero_rank"), "");
}
