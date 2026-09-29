//! п.30 аудита 2026-09-28 (§D): игровое увольнение из отряда — экран героя.
//!
//! У оригинала это кнопка `dismiss` листа персонажа (`InventoryScreen.txt`,
//! `is_tip_dismiss`) → команда `0` контроллера `InventoryFormImp3` (`sub_58A560` case
//! `0`) → `sub_589E10`: модальный вопрос `if_can_dismiss` («Вы действительно хотите
//! уволить %s?», `str_res.txt:111`) с подставленным именем героя, «да» — перевод бойца
//! `4 → 8` (`sub_5287F0`, тот же хвост, что у скриптового `remove_hero`) с репликами
//! `dismiss`/`leave`. Кнопка гейтится байтом `+108` записи (`sub_589B10`) — это
//! `!cannot_dismiss`, а `cannot_dismiss = yes` в данных стоит ровно у `player`.
//!
//! Скриптовая половина у порта была (`squad_remove`); этой задачей появилась игровая.
//! Всё через настоящие пути ввода: клик — `debug_screen_click`/`debug_screen_release`
//! по прямоугольнику `debug_screen_widget_rect`, ответ — `on_event(UiEvent::Key)` с
//! `Y`/`N` (слот 37 `sub_477370`, как у всех вопросов порта). CPU-only, молча
//! пропускается без корпуса.

use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use kdgame::level::scene::GameScene;
use kdgame::logic::campaign;
use kdgame::logic::pol::runtime::{self, PolRuntime};
use kdgame::logic::pol::world::ScriptWorld as _;
use kdgame::shell::Assets;
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{GpuScene, SceneCtx, UiElementState, UiEvent};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use winit::keyboard::KeyCode;

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";
const DEFAULT_MAPS: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_maps/Maps";
const WIDTH: i32 = 1280;
const HEIGHT: i32 = 720;

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR))
}

fn corpus_available() -> bool {
    let base = game_dir();
    let maps = PathBuf::from(
        std::env::var_os("KDR_MAPS")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(DEFAULT_MAPS)),
    );
    if base.is_dir() && maps.is_dir() {
        return true;
    }
    if std::env::var_os("KDR_GAME_DIR").is_some() {
        panic!("KDR_GAME_DIR был задан явно как {base:?}, но это не похоже на установку игры");
    }
    false
}

/// h_house с ЧИСТОЙ кампанией — тот же приём, что у `parity_levelup.rs`.
fn load() -> Option<GameScene> {
    let bytes = std::fs::read(
        std::env::var_os("KDR_MAPS")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(DEFAULT_MAPS))
            .join("h_house.mllev"),
    )
    .ok()?;
    runtime::install(PolRuntime::from_sources(Vec::new()));
    campaign::reset();
    kdgame::logic::squad::roster::reset();
    kdgame::logic::rng::pin_seed(Some(0x1e7e_1e7e));
    let mut scene =
        GameScene::load_from_bytes(Rc::new(Assets::new(game_dir())), "h_house", &bytes).ok()?;
    scene.debug_set_frame_size(WIDTH as u32, HEIGHT as u32);
    Some(scene)
}

fn ctx_bundle() -> (SilentPlayer, TextRenderer) {
    (SilentPlayer, TextRenderer::from_bytes(BUNDLED_FONT))
}

fn tick(scene: &mut GameScene) {
    let (sound, text) = ctx_bundle();
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    scene.tick(Duration::from_millis(50), &mut ctx);
}

fn press_key(scene: &mut GameScene, code: KeyCode) {
    let (sound, text) = ctx_bundle();
    let mut ctx = SceneCtx {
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
            &mut ctx,
        );
    }
}

/// Клик по КНОПКЕ открытого листа: нажатие вдавливает, отпускание выполняет
/// (`sub_4BD3E0`) — тот же ход, что у `parity_levelup.rs`.
fn click_button(scene: &mut GameScene, widget: &str) {
    let (x, y) = {
        let [left, top, right, bottom] = scene
            .debug_screen_widget_rect("InventoryScreen", widget, WIDTH, HEIGHT)
            .unwrap_or_else(|| panic!("InventoryScreen/{widget} есть в таблице"));
        ((left + right) / 2, (top + bottom) / 2)
    };
    assert!(
        scene.debug_screen_click(x, y, WIDTH, HEIGHT),
        "клик ({x},{y}) съеден интерфейсом"
    );
    scene.debug_screen_release(x, y, WIDTH, HEIGHT);
}

fn open_sheet(scene: &mut GameScene, hero: usize) {
    scene.debug_select(hero);
    press_key(scene, KeyCode::KeyI);
    assert_eq!(
        scene.current_screen(),
        Some("InventoryScreen"),
        "I открывает лист персонажа"
    );
    tick(scene);
}

fn body_by_name(scene: &GameScene, sys_name: &str) -> usize {
    scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == sys_name)
        .map(|(number, _)| number)
        .unwrap_or_else(|| panic!("на уровне стоит {sys_name}"))
}

/// ⭐ Гейт `cannot_dismiss`: у самого игрока кнопка мертва — вопрос не поднимается
/// (`sub_589B10`: `sub_46D2B0(экран, 0, гейт && *(описание+108) != 0)`).
#[test]
fn the_dismiss_button_of_the_player_himself_is_gated() {
    if !corpus_available() {
        return;
    }
    let Some(mut scene) = load() else {
        return;
    };
    let player = body_by_name(&scene, "player");
    assert!(
        scene.body(player).cannot_dismiss,
        "в данных cannot_dismiss=yes стоит ровно у player"
    );
    open_sheet(&mut scene, player);
    click_button(&mut scene, "dismiss");
    assert_eq!(
        scene.debug_dismiss_question(),
        None,
        "кнопка игрока мертва: вопроса нет"
    );
    assert_eq!(
        scene.current_screen(),
        Some("InventoryScreen"),
        "лист остаётся открытым"
    );
}

/// ⭐ «Да» уводит из отряда: вопрос поднимается с именем героя, `Y` закрывает лист и
/// уводит бойца из команды (строка команды пустеет, слово записи — `8`, гражданские),
/// реплики `dismiss`/`leave` уходят той же рассылкой, что у скриптового увольнения.
#[test]
fn answering_yes_removes_the_hero_from_the_squad() {
    if !corpus_available() {
        return;
    }
    let Some(mut scene) = load() else {
        return;
    };
    // Второй боец отряда: Бартоломею пускает свежая роспись (`roster.allow` — то, что в
    // живой игре пишет акт add_hero), вступление — настоящей дверью `squad_add`.
    kdgame::logic::squad::roster::with(|roster| roster.allow("bartolomiu"));
    assert!(
        scene.squad_add("bartolomiu"),
        "вербовка Бартоломею прошла (гейты мест/категорий пустому отряду не мешают)"
    );
    let hero = body_by_name(&scene, "bartolomiu");
    assert_eq!(
        scene.body(hero).team,
        "player",
        "после вступления он в отряде"
    );
    open_sheet(&mut scene, hero);

    click_button(&mut scene, "dismiss");
    assert_eq!(
        scene.debug_dismiss_question(),
        Some("bartolomiu"),
        "вопрос поднялся, с sys_name героя"
    );
    press_key(&mut scene, KeyCode::KeyY);
    assert_eq!(scene.debug_dismiss_question(), None, "Y снял вопрос");
    assert_eq!(
        scene.current_screen(),
        None,
        "«да» закрывает экран героя (хвост sub_589E10 гасит форму)"
    );
    assert_ne!(
        scene.body(hero).team,
        "player",
        "боец больше не в команде игрока"
    );
    assert!(
        !scene.is_gone(hero),
        "уволенный жив — он гражданский, не труп"
    );
}

/// ⭐ «Нет» не делает ничего: вопрос снят, лист открыт, боец в отряде.
#[test]
fn answering_no_keeps_the_hero_in_the_squad() {
    if !corpus_available() {
        return;
    }
    let Some(mut scene) = load() else {
        return;
    };
    kdgame::logic::squad::roster::with(|roster| roster.allow("bartolomiu"));
    assert!(scene.squad_add("bartolomiu"));
    let hero = body_by_name(&scene, "bartolomiu");
    open_sheet(&mut scene, hero);
    click_button(&mut scene, "dismiss");
    assert_eq!(scene.debug_dismiss_question(), Some("bartolomiu"));
    press_key(&mut scene, KeyCode::KeyN);
    assert_eq!(scene.debug_dismiss_question(), None, "N снял вопрос");
    assert_eq!(
        scene.current_screen(),
        Some("InventoryScreen"),
        "лист остаётся открытым"
    );
    assert_eq!(scene.body(hero).team, "player", "боец остался в отряде");
}
