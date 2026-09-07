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

/// Боевая смена и возврат (слово владельца: «меняются в зависимости от состояния врагов»).
/// Видимый враг с опасностью выше порога 50 поднимает ступень — после опроса 0.5 с и
/// задержки роста 2.0 с; гашение боя (`debug_pin_combat_mode(Some(false))`, ≙ гейт
/// `sub_5C3800`) возвращает ступень 1 — уже через 5.0 с спада.
#[test]
fn combat_with_visible_enemies_lifts_the_theme_and_it_falls_back() {
    let Some(mut scene) = scene() else {
        return;
    };
    let calm = scene.debug_theme().expect("тема выбрана при входе");
    assert_eq!(calm.index, 1);

    // 4 s игрового времени: успевает пройти и опрос 0.5 с, и задержка роста 2.0 с.
    // Патрульный дрон в зоне `player` попадает в поле зрения отряда сам, без ходьбы
    // (тот же случай, что у значков врагов KDR-94).
    for _ in 0..250 {
        frame(&mut scene);
    }
    let lifted = scene.debug_theme().expect("тема не может исчезнуть");
    assert!(
        lifted.danger_sum > 50,
        "на h_house отряд видит врага с опасностью > 50 (дрон = 240), а сцена видит {}",
        lifted.danger_sum
    );
    assert_ne!(
        lifted.index, 1,
        "боевая ступень обязана сменить спокойную, сцена видит опасность {}",
        lifted.danger_sum
    );
    assert_ne!(lifted.file, calm.file, "смене подлежит сам файл темы");

    // Гашение боя — гейт `sub_5C3800` отвечает «вне боя» независимо от видимости:
    // индекс мгновенно считается 1, но файл меняется только после 5.0 с спада.
    scene.debug_pin_combat_mode(Some(false));
    let falling = scene.debug_theme().expect("тема на месте");
    for _ in 0..100 {
        frame(&mut scene);
    }
    let still_falling = scene.debug_theme().expect("тема на месте");
    let _ = (falling, still_falling); // промежуточные кадры — спад ещё не сгорел
    for _ in 0..200 {
        frame(&mut scene);
    }
    let settled = scene.debug_theme().expect("тема на месте");
    assert_eq!(
        settled.file, calm.file,
        "после боя тема возвращается к спокойной"
    );
    assert_eq!(settled.index, 1);
}
