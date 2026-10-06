//! **Проверка ПРОВОДКИ**: тема карты действительно доезжает до плеера.
//!
//! Проверка разбора это не видит, поэтому здесь всё идёт СОБЫТИЯМИ — загрузить уровень настоящим
//! путём игры, протикать кадровый `tick` и читать шов [`GameScene::debug_theme`]: что плеер решил
//! играть СЕЙЧАС и что сцена ему подаёт (боевой режим, суммарная опасность видимых врагов).
//!
//! Оригинал: таблица `Scripts/ThemesManager/Themes.txt` (ключ = имя карты, запасной = номер
//! эпизода, три трека под индексами 1..3), индекс ведёт `EnemyMusicChanger` (`sub_50E110`) по сумме
//! `danger_points` видимых врагов с порогами 50/100, плеер (`sub_510280`) тянет смену на 2.0 с при
//! росте и 5.0 с при спаде.

use crate::common::game_dir;
use kdgame::core::config::SystemConfig;
use kdgame::data::Assets;
use kdgame::level::scene::{DebugOptions, GameScene};
use skin_ui::audio::SoundPlayer;
use skin_ui::scene::{GpuScene, SceneCtx};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::rc::Rc;
use std::time::Duration;

/// `h_house` — первая карта кампании: в `Themes.txt` её имени НЕТ, работает запасной ключ —
/// номер эпизода `0` → `punkzone01/punkzone02/punkzone05`. Кроме того, на ней стоит
/// патрульный дрон (`tech.txt`, `danger_points = 240`) в зоне `player` — рядом с отрядом.
const LEVEL: &str = "h_house";

struct SilentPlayer;

impl SoundPlayer for SilentPlayer {
    fn play_oneshot(&self, _path: &std::path::Path) {}
}

fn scene() -> Option<GameScene> {
    if !game_dir()
        .join("Data_unpacked/kdr_maps/Maps")
        .join(format!("{LEVEL}.mllev"))
        .exists()
    {
        eprintln!(
            "skip: KDR level corpus unavailable ({})",
            game_dir().display()
        );
        return None;
    }
    let assets = Rc::new(Assets::new(game_dir()));
    Some(
        GameScene::load_debug(
            assets,
            LEVEL,
            &DebugOptions::default(),
            &SystemConfig::default(),
        )
        .expect("h_house must load"),
    )
}

/// `EnemyMusicChanger` и сразу `sub_558C60(индекс, 1)`), ещё до всякого тика: на входе
/// spectator пуст, сумма опасности нулевая, индекс 1. Имя `h_house` в таблице отсутствует —
/// работает запасной ключ «эпизод 0» (`{ДАН}` Themes.txt).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn entering_a_level_starts_its_calm_theme() {
    let Some(scene) = scene() else {
        return;
    };
    let theme = scene
        .debug_theme()
        .expect("тема обязана быть выбрана при входе на уровень");
    assert_eq!(
        theme.file, "sounds/themes/punkzone01.ogg",
        "запасной ключ эпизода 0 даёт punkzone01 спокойной ступенью"
    );
    assert_eq!(theme.index, 1, "на входе играет спокойная ступень");
    assert_eq!(
        theme.danger_sum, 0,
        "до первого кадра сцена ещё никого не видела"
    );
}

/// Боевая смена и возврат (слово владельца: «меняются в зависимости от состояния врагов»): полный
/// тракт `tick` → `music.tick(clock, combat_mode, danger)` → muffle. Карта `sewer`: канализация без
/// людей и вступительной сцены, очередь кампании пуста с первого кадра, поэтому тик музыки (на
/// h_house закрыт гейтом `sub_510260`, пока интро водит телами) открыт сразу; в Themes.txt `sewer`
/// нет — запасной ключ эпизода 0. Опасность — флагом `-seedanger 110` (аналог `-sandbox`): живой
/// замер требует вести бойца к врагу, здесь проверяется канал «сцена → плеер»; 110 — реальный вес
/// Лорис (`people.txt`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn seeing_a_dangerous_enemy_lifts_the_theme_and_it_falls_back() {
    if !game_dir()
        .join("Data_unpacked/kdr_maps/Maps/sewer.mllev")
        .exists()
    {
        eprintln!(
            "skip: KDR level corpus unavailable ({})",
            game_dir().display()
        );
        return;
    }
    let assets = Rc::new(Assets::new(game_dir()));
    let options = DebugOptions {
        seen_danger: Some(110),
        ..DebugOptions::default()
    };
    let mut scene = GameScene::load_debug(assets, "sewer", &options, &SystemConfig::default())
        .expect("sewer must load");
    let calm = scene.debug_theme().expect("тема выбрана при входе");
    assert_eq!(
        calm.file, "sounds/themes/punkzone01.ogg",
        "sewer = эпизод 0 -> спокойный punkzone01"
    );
    // Опасность 110 (> 100) уже закреплена флагом; окно хода игрока открывает старт хода (`0x50E141`).
    scene.debug_start_player_turn_for_music();
    let mut lifted = false;
    for _ in 0..80 {
        frame_ms(&mut scene, 100);
        if scene
            .debug_theme()
            .map(|theme| theme.file == "sounds/themes/punkzone05.ogg")
            .unwrap_or(false)
        {
            lifted = true;
            break;
        }
    }
    assert!(lifted, "опасность > 100 подняла тему до punkzone05 за 8 с");
    assert_eq!(
        scene.debug_theme().unwrap().danger_sum,
        110,
        "пин доехал до входа плеера"
    );

    // Бой стих: гейт `sub_5C3800` ("вне боя") даёт индекс 1 — закреплённая опасность
    // больше не важна, но файл меняется только после 5.0 с СПАДА.
    scene.debug_pin_combat_mode(Some(false));
    let mut fell = false;
    for _ in 0..120 {
        frame_ms(&mut scene, 100);
        if scene
            .debug_theme()
            .map(|theme| theme.file == "sounds/themes/punkzone01.ogg")
            .unwrap_or(false)
        {
            fell = true;
            break;
        }
    }
    assert!(fell, "после боя тема вернулась к спокойной (спад 5 с)");
    assert_eq!(scene.debug_theme().unwrap().index, 1);
}

/// Первый ход игрока начинается на загрузке (sentinel-кадр драйвера), а плеер музыки подписывается
/// на входе в уровень: старт этого хода обязан дойти до счётчика опасности, иначе весь бой первого
/// хода (на `freezone` — весь бой с Лорис, 999 ОД «до конца хода») идёт при ступени 1.
/// Опасность 110 закреплена флагом; ручной старт хода НЕ зовётся — окно открывает сама загрузка.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_first_player_turn_of_a_level_opens_the_danger_window() {
    if !game_dir()
        .join("Data_unpacked/kdr_maps/Maps/freezone.mllev")
        .exists()
    {
        eprintln!(
            "skip: KDR level corpus unavailable ({})",
            game_dir().display()
        );
        return;
    }
    let assets = Rc::new(Assets::new(game_dir()));
    let options = DebugOptions {
        seen_danger: Some(110),
        ..DebugOptions::default()
    };
    let mut scene = GameScene::load_debug(assets, "freezone", &options, &SystemConfig::default())
        .expect("freezone must load");
    assert!(scene.player_side_has_the_turn(), "на входе идёт ход игрока");
    let mut lifted = false;
    for _ in 0..80 {
        frame_ms(&mut scene, 100);
        if scene
            .debug_theme()
            .is_some_and(|theme| theme.file == "sounds/themes/punkzone05.ogg")
        {
            lifted = true;
            break;
        }
    }
    assert!(
        lifted,
        "опасность > 100 на первом ходу подняла тему до punkzone05"
    );
}

/// Кадр с крупным шагом часов: очереди актов и задержки плеера живут в ИГРОВОМ времени,
/// и 100 мс за кадр проезжают интро и дедлайны без сотен пустых кадров.
fn frame_ms(scene: &mut GameScene, ms: u64) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    scene.tick(Duration::from_millis(ms), &mut ctx);
}

// Числа опасности по ДАННЫМ — ответ на «не было перехода даже при 6 врагах»: {ДАН} people.txt
// колонка 30 (`danger_points`): soldier = 15, soldier_b = 15, specops = 30, loris = 110, lor = 20,
// player = 0; tech.txt колонка 44: patrol_drone = 5, advert_bot = 0.

/// Числа читаются ЗАГРУЗЧИКАМИ ПОРТА из настоящих таблиц игры, а не вписаны в тест:
/// расхождение с выписанными выше значениями обязано уронить тест, а не тихо устареть.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_shipped_danger_points_match_the_numbers_given_to_the_owner() {
    let base = game_dir();
    if !base
        .join("Data_unpacked/kdr_scripts/Scripts/Logic/people.txt")
        .exists()
    {
        eprintln!("skip: KDR data corpus unavailable ({})", base.display());
        return;
    }
    let assets = Rc::new(Assets::new(base.clone()));
    let tables = kdgame::logic::people::PeopleTables::load(&assets)
        .expect("shipped people/tech tables must load");

    let danger = |name: &str| tables.people.get(name).map(|row| row.danger_points);
    assert_eq!(danger("soldier"), Some(15), "people.txt: soldier");
    assert_eq!(danger("soldier_b"), Some(15), "people.txt: soldier_b");
    assert_eq!(danger("specops"), Some(30), "people.txt: specops");
    assert_eq!(danger("loris"), Some(110), "people.txt: loris");
    assert_eq!(danger("lor"), Some(20), "people.txt: lor");
    assert_eq!(danger("player"), Some(0), "people.txt: player");

    let tech_danger = |name: &str| tables.tech.get(name).map(|row| row.danger_points);
    assert_eq!(
        tech_danger("patrol_drone"),
        Some(5),
        "tech.txt: patrol_drone"
    );
    assert_eq!(tech_danger("advert_bot"), Some(0), "tech.txt: advert_bot");
}

/// Арифметика порогов на этих же числах, через плеер: 6 солдат (90) — ступень 2,
/// 2 солдата + 2 дрона (40) — ступень 1 (перехода НЕТ, и это как в оригинале),
/// Лорис (110) — ступень 3. Опрос 0.5 с и задержка роста 2.0 с — «не сразу» тоже норма.
#[test]
fn six_plain_soldiers_cross_the_threshold_but_two_plus_two_drones_do_not() {
    let shipped = "head\tthemes\r\n\
        h_house\t\r\n\
        \tcalm.ogg\r\n\talert.ogg\r\n\tcombat.ogg\r\n";
    let mut director = kdgame::logic::music::MusicDirector::new();
    director.enter_level(
        kdgame::logic::music::ThemeTable::parse(shipped.as_bytes()),
        "h_house",
        0,
        false,
    );

    // Шесть обычных солдат, увиденных одновременно: 6 × 15 = 90 ∈ (50, 100] → ступень 2.
    director.on_player_turn_start(); // без окна хода игрока `sub_50E110` не считает (`0x50E141`)
    director.tick(1.0, true, 6 * 15);
    director.tick(4.0, true, 6 * 15);
    assert_eq!(
        director.debug_theme().map(|(_, file)| file.to_owned()),
        Some("alert.ogg".to_owned()),
        "6 солдат = 90 > 50: боевая ступень 2"
    );

    // Новый директор: два солдата и два патрульных дрона: 2 × 15 + 2 × 5 = 40 ≤ 50.
    let mut director = kdgame::logic::music::MusicDirector::new();
    director.enter_level(
        kdgame::logic::music::ThemeTable::parse(shipped.as_bytes()),
        "h_house",
        0,
        false,
    );
    director.on_player_turn_start(); // без окна хода игрока `sub_50E110` не считает (`0x50E141`)
    director.tick(1.0, true, 2 * 15 + 2 * 5);
    director.tick(4.0, true, 2 * 15 + 2 * 5);
    assert_eq!(
        director.debug_theme().map(|(_, file)| file.to_owned()),
        Some("calm.ogg".to_owned()),
        "2 солдата + 2 дрона = 40 ≤ 50: спокойная тема остаётся"
    );

    // Лорис одна: 110 > 100 → сразу третья ступень (с задержкой роста 2.0 с).
    let mut director = kdgame::logic::music::MusicDirector::new();
    director.enter_level(
        kdgame::logic::music::ThemeTable::parse(shipped.as_bytes()),
        "h_house",
        0,
        false,
    );
    director.on_player_turn_start(); // без окна хода игрока `sub_50E110` не считает (`0x50E141`)
    director.tick(1.0, true, 110);
    director.tick(4.0, true, 110);
    assert_eq!(
        director.debug_theme().map(|(_, file)| file.to_owned()),
        Some("combat.ogg".to_owned()),
        "Лорис = 110 > 100: третья ступень"
    );
}
