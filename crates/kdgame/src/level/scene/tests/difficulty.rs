//! Сложность живёт в КАМПАНИИ (`dword_70FD70`): новая игра берёт её из `game.type` (`sub_50E530(0)` → слот 6 `sub_54BF90`), загрузка — из сейва (`sub_54AE70`), расстановка читает геттер `sub_549F10`, а не конфиг.
//! Путь каждой проверки настоящий: карта грузится целиком, переход — [`GameScene::arrive_at_named_level`], сейв — `snapshot` и загрузка `LevelSource::Save` через JSON.

use super::*;

fn config_with_game_type(value: i64) -> SystemConfig {
    let mut config = SystemConfig::default();
    config.set_int("game.type", value);
    config
}

/// Новая игра на `china_town` с заданным `game.type` в конфиге.
fn new_game_china_town(game_type: i64) -> GameScene {
    kdr44_reset();
    let config = config_with_game_type(game_type);
    GameScene::open(
        Rc::new(Assets::new(game_dir())),
        LoadRequest::new(LevelSource::Name("china_town"))
            .config(&config)
            .progress(&mut ignore_load_progress),
    )
    .expect("china_town грузится")
}

fn campaign_difficulty() -> Option<i32> {
    crate::logic::campaign::peek(crate::logic::campaign::Campaign::difficulty)
}

/// `street_trader` (`quantity = 2`): `ceil(2 * scale)` — 1 тело при 0.4 (`game.type 0`), 2 при 1.0 (`game.type 3`).
fn traders(scene: &GameScene) -> usize {
    kdr44_count(scene, "street_trader")
}

/// Новая игра кладёт `game.type` конфига в кампанию, и расстановка берёт число оттуда: «Розовый мир» даёт одного торговца, «Герои умирают первыми» — двух.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_new_game_takes_the_difficulty_from_the_config() {
    let pink = new_game_china_town(0);
    assert_eq!(campaign_difficulty(), Some(0));
    assert_eq!(traders(&pink), 1, "ceil(2 * 0.4)");
    drop(pink);
    let heroes = new_game_china_town(3);
    assert_eq!(campaign_difficulty(), Some(3));
    assert_eq!(traders(&heroes), 2, "ceil(2 * 1.0)");
}

/// Смена `game.type` посреди партии на расстановку не влияет: переход на другую карту и обратно оставляет сложность новой игры (в оригинале геттер читает поле кампании, не конфиг).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn changing_the_config_mid_game_does_not_change_the_campaign_difficulty() {
    let mut china = new_game_china_town(0);
    assert_eq!(traders(&china), 1);
    // Игрок поменял сложность в опциях: правка доходит до `system_config` следующей карты.
    china.level.system_config.set_int("game.type", 3);
    let mut house = china
        .arrive_at_named_level("h_house", None)
        .expect("h_house грузится");
    let china_again = house
        .arrive_at_named_level("china_town", None)
        .expect("china_town грузится");
    assert_eq!(campaign_difficulty(), Some(0), "сложность партии прежняя");
    assert_eq!(
        traders(&china_again),
        1,
        "расстановка идёт по сложности кампании, а не по новому конфигу"
    );
}

/// Сейв несёт сложность; загрузка возвращает её даже при другом `game.type` в конфиге.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_save_carries_the_difficulty_and_a_load_restores_it() {
    let china = new_game_china_town(0);
    let save = china.snapshot().expect("сейв снимается");
    assert_eq!(save.campaign.as_ref().map(|c| c.difficulty), Some(Some(0)));
    drop(china);
    // Другая партия с другой сложностью поверх.
    drop(new_game_china_town(3));
    assert_eq!(campaign_difficulty(), Some(3));
    kdr44_reset();
    let restored = GameScene::open(
        Rc::new(Assets::new(game_dir())),
        LoadRequest::new(LevelSource::Save(&save))
            .config(&SystemConfig::default())
            .progress(&mut ignore_load_progress),
    )
    .expect("сейв открывается");
    assert_eq!(
        campaign_difficulty(),
        Some(0),
        "загрузка берёт число из сейва, а не из конфига (там 2 по умолчанию)"
    );
    drop(restored);
}
