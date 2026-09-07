//! ⭐ **KDR-46, проверка ПРОВОДКИ**: тема карты действительно доезжает до плеера.
//!
//! `crates/muffle` умеет играть темы с самого своего появления, но `play_theme` не звался ни
//! разу: музыка в игре отсутствовала целиком. Проверка разбора это не видит, поэтому здесь
//! всё идёт СОБЫТИЯМИ — загрузить уровень настоящим путём игры, протикать кадровый `tick`
//! и читать шов [`GameScene::debug_theme`]: что плеер решил играть СЕЙЧАС и что сцена ему
//! подаёт (боевой режим, суммарная опасность видимых врагов).
//!
//! Оригинал: таблица `Scripts/ThemesManager/Themes.txt` (ключ = имя карты, запасной = номер
//! эпизода, три трека под индексами 1..3), индекс ведёт `EnemyMusicChanger` (`sub_50E110`)
//! по сумме `danger_points` видимых врагов с порогами 50/100, плеер (`sub_510280`) тянет
//! смену на 2.0 с при росте и 5.0 с при спаде. Разведка —
//! `docs/superpowers/specs/2026-09-07-kdr46-music-themes.md`.

use kdgame::core::config::SystemConfig;
use kdgame::level::scene::{DebugOptions, GameScene};
use kdgame::shell::Assets;
use skin_ui::audio::SoundPlayer;
use skin_ui::scene::{GpuScene, SceneCtx};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";

/// `h_house` — первая карта кампании: в `Themes.txt` её имени НЕТ, работает запасной ключ —
/// номер эпизода `0` → `punkzone01/punkzone02/punkzone05`. Кроме того, на ней стоит
/// патрульный дрон (`tech.txt`, `danger_points = 240`) в зоне `player` — рядом с отрядом.
const LEVEL: &str = "h_house";

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR))
}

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

fn frame(scene: &mut GameScene) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    scene.tick(Duration::from_millis(16), &mut ctx);
}

/// Вход на карту запускает её спокойную тему немедленно (≙ `sub_558AE0` — привязка
/// `EnemyMusicChanger` и сразу `sub_558C60(индекс, 1)`), ещё до всякого тика: на входе
/// spectator пуст, сумма опасности нулевая, индекс 1. Имя `h_house` в таблице отсутствует —
/// работает запасной ключ «эпизод 0» (`[ДАН]` Themes.txt).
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

/// Боевая смена и возврат (слово владельца: «меняются в зависимости от состояния врагов»),
/// полный кадровой тракт сцены: `tick` → `music.tick(clock, combat_mode, danger)` → muffle.
///
/// Карта — `sewer`: тихая канализация без людей и без вступительной сцены, очередь кампании
/// пуста с первого кадра, поэтому кадровый тик музыки ( который на h_house честно закрыт
/// гейтом `sub_510260`, пока интро водит телами) открыт сразу. `sewer` в Themes.txt нет —
/// работает запасной ключ эпизода 0 (тот же набор punkzone, что и у h_house).
///
/// Опасность подменяется швом [`GameScene::debug_pin_seen_danger`] — порт-аналогом
/// `debug_pin_combat_mode`: живой замер требует свести бойца к врагу ходьбой по карте
/// (замер 2026-09-07 на h_house: у конца маршрута к дрону сцена видит specops,
/// `danger_sum == 30`, при уходе — снова 0), а проверке проводки важен канал «сцена →
/// плеер». Значение 110 — реальный вес Лорис (`people.txt`): ровно сценарий владельца
/// «увидел опасного врага — тема сменилась».
#[test]
fn seeing_a_dangerous_enemy_lifts_the_theme_and_it_falls_back() {
    if !game_dir()
        .join("Data_unpacked/kdr_maps/Maps/sewer.mllev")
        .exists()
    {
        eprintln!("skip: KDR level corpus unavailable ({})", game_dir().display());
        return;
    }
    let assets = Rc::new(Assets::new(game_dir()));
    let mut scene = GameScene::load_debug(
        assets,
        "sewer",
        &DebugOptions::default(),
        &SystemConfig::default(),
    )
    .expect("sewer must load");
    let calm = scene.debug_theme().expect("тема выбрана при входе");
    assert_eq!(
        calm.file, "sounds/themes/punkzone01.ogg",
        "sewer = эпизод 0 -> спокойный punkzone01"
    );
    // Боевой режим включается пином (на sewer он зависит от населения карты, а вход
    // смены ступеней -- не флаг боя, а ВИДИМАЯ опасность): сумма 110 > 100. Опрос 0.5 с,
    // затем задержка РОСТА 2.0 с -- раньше файла не сменить.
    scene.debug_pin_combat_mode(Some(true));
    scene.debug_pin_seen_danger(Some(110));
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
    assert_eq!(scene.debug_theme().unwrap().danger_sum, 110, "пин доехал до входа плеера");

    // Бой стих: гейт `sub_5C3800` ("вне боя") даёт индекс 1, но файл меняется только
    // после 5.0 с СПАДА.
    scene.debug_pin_combat_mode(Some(false));
    scene.debug_pin_seen_danger(None);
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
