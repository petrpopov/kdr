//! TD-M01: выход из главного меню через вопрос `mm_quit`. Снято с 4799F0 → 47A9C0
//! (стоковый движок 1.64, дизассемблер: 479A59 call 47A9C0; 479A8A test; 479A8C je;
//! 479A93 mov [eax+0xC],1); НЕ запись запуска оригинала. Аудит:
//! docs/audit/2026-09-12-top-down-parity.md §1 TD-M01; проба-источник:
//! docs/audit/probes/2026-09-12-top-down.rs (перенесена дословно, KDR-147 волна 1).
//!
//! Контракт: клик `exit` открывает вопрос и НЕ завершает процесс; согласие (Y или кнопка
//! «да») завершает; отказ возвращает в то же меню, которое продолжает отвечать на ввод.

use kdgame::core::config::SystemConfig;
use kdgame::shell::{scenes::MenuScene, Assets};
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{Scene, SceneCmd, SceneCtx, UiElementState, UiEvent};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::{path::PathBuf, rc::Rc};
use winit::keyboard::KeyCode;

fn assets() -> Rc<Assets> {
    let base = std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"));
    assert!(
        base.join("Data_unpacked/kdr_scripts/Scripts/interface/MainMenu.txt")
            .is_file(),
        "нет контрольных ресурсов: это ошибка, не skip"
    );
    Rc::new(Assets::new(base))
}

fn ctx_pair() -> (SilentPlayer, TextRenderer) {
    (SilentPlayer, TextRenderer::from_bytes(BUNDLED_FONT))
}

fn click(menu: &mut MenuScene, name: &str, ctx: &mut SceneCtx) -> SceneCmd {
    let (_, [l, t, r, b]) = menu
        .buttons()
        .into_iter()
        .find(|(n, _)| n == name)
        .unwrap_or_else(|| panic!("кнопка {name} должна существовать"));
    menu.on_event(
        UiEvent::MouseMove {
            x: (l + r) / 2,
            y: (t + b) / 2,
        },
        ctx,
    );
    menu.on_event(UiEvent::MouseDown, ctx);
    menu.on_event(UiEvent::MouseUp, ctx)
}

fn key(menu: &mut MenuScene, code: KeyCode, ctx: &mut SceneCtx) -> SceneCmd {
    menu.on_event(
        UiEvent::Key {
            code,
            state: UiElementState::Pressed,
            repeat: false,
        },
        ctx,
    )
}

#[test]
fn main_menu_exit_first_asks_for_confirmation() {
    let (sound, text) = ctx_pair();
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    let mut menu = MenuScene::open(assets(), "MainMenu", SystemConfig::default());
    let cmd = click(&mut menu, "exit", &mut ctx);
    assert!(
        !matches!(cmd, SceneCmd::Quit),
        "4799F0 сначала показывает mm_quit; до ответа завершать процесс нельзя"
    );
    assert!(
        menu.exit_question_pending(),
        "клик exit обязан поднять вопрос, а не молча проигнорироваться"
    );
}

#[test]
fn exit_confirmed_by_yes_quits() {
    let (sound, text) = ctx_pair();
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    let mut menu = MenuScene::open(assets(), "MainMenu", SystemConfig::default());
    click(&mut menu, "exit", &mut ctx);
    let cmd = key(&mut menu, KeyCode::KeyY, &mut ctx);
    assert!(
        matches!(cmd, SceneCmd::Quit),
        "согласие с вопросом — единственный путь к завершению (479A93)"
    );
    assert!(!menu.exit_question_pending());
}

#[test]
fn exit_refused_by_no_returns_to_the_live_menu() {
    let (sound, text) = ctx_pair();
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    let mut menu = MenuScene::open(assets(), "MainMenu", SystemConfig::default());
    click(&mut menu, "exit", &mut ctx);
    let cmd = key(&mut menu, KeyCode::KeyN, &mut ctx);
    assert!(
        !matches!(cmd, SceneCmd::Quit),
        "отказ возвращает в меню, процесс жив"
    );
    assert!(!menu.exit_question_pending(), "вопрос закрыт отказом");
    // Меню продолжает отвечать: повторный клик снова поднимает вопрос.
    let _ = click(&mut menu, "exit", &mut ctx);
    assert!(
        menu.exit_question_pending(),
        "форма после отказа жива и снова спрашивает"
    );
}
