//! TD-V01: политика пропуска роликов. Снято с 46C2CC (Space) / 46C2D5 (Esc) стокового
//! движка 1.64 по дизассемблеру; НЕ запись запуска оригинала. Аудит:
//! docs/audit/2026-09-12-top-down-parity.md §1 TD-V01; проба-источник:
//! docs/audit/probes/2026-09-12-top-down.rs (перенесена дословно, KDR-147 волна 1).
//!
//! Контракт: Space завершает текущий клип (следующий); Esc заканчивает ВСЮ очередь и
//! возвращает на следующий экран; прочие клавиши/отпускания/autorepeat ничего не делают.
//! ⭐ §A10 аудита 28.09: МЫШЬ НЕ ПРОПУСКАЕТ РОЛИК — вложенный цикл `sub_46BCE0` читает ровно
//! два флаговых байта «удерживается» (`byte_70DCC1` = Space, `byte_70DC89` = Esc) и ни одного
//! мышиного поля снимка `0x70DA4x..0x70DA8x`; прежний «MouseDown → следующий клип» был
//! изобретением порта и снят.

use kdgame::shell::scenes::{FilmClip, FilmScene};
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{FrameSource, Scene, SceneCmd, SceneCtx, SceneNode, UiElementState, UiEvent};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::time::Duration;
use winit::keyboard::KeyCode;

struct Still;
impl FrameSource for Still {
    fn next_rgba(&mut self, _: Duration) -> Option<(&[u8], u32, u32)> {
        Some((&[0, 0, 0, 255], 1, 1))
    }
    fn finished(&self) -> bool {
        false
    }
}

struct Target;
impl Scene for Target {
    fn render(&mut self, _: &mut SceneCtx) -> skin_ui::raster::Canvas {
        skin_ui::raster::Canvas::new(800, 600)
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}

fn films() -> FilmScene {
    FilmScene::from_clips(
        (0..3)
            .map(|_| FilmClip::playing(Box::new(Still), None))
            .collect(),
        SceneNode::Canvas(Box::new(Target)),
    )
}

fn key(code: KeyCode) -> UiEvent {
    UiEvent::Key {
        code,
        state: UiElementState::Pressed,
        repeat: false,
    }
}

#[test]
fn escape_skips_the_entire_playlist_not_one_clip() {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    let mut scene = films();
    let cmd = scene.on_event(key(KeyCode::Escape), &mut ctx);
    assert!(
        matches!(cmd, SceneCmd::Switch(_)),
        "Esc должен завершить весь список (46C2E6), а не один ролик"
    );
}

#[test]
fn an_unrelated_key_does_not_skip_a_film() {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    let mut scene = films();
    let cmd = scene.on_event(key(KeyCode::KeyA), &mut ctx);
    assert!(
        matches!(cmd, SceneCmd::Continue),
        "46BCE0 проверяет Space/Esc, не произвольную клавишу"
    );
}

/// ⭐ §A10 аудита 28.09: клик мышью НЕ пропускает ролик. Цикл оригинала читает только
/// `byte_70DCC1`/`byte_70DC89` (Space/Esc массива «удерживается»); мышиного снимка в нём нет.
#[test]
fn a_mouse_click_does_not_skip_a_film() {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    let mut scene = films();
    // Три нажатия подряд — по числу клипов: ни одно не продвинуло очередь.
    for _ in 0..3 {
        let cmd = scene.on_event(UiEvent::MouseDown, &mut ctx);
        assert!(
            matches!(cmd, SceneCmd::Continue),
            "мышь не работает до самого конца очереди (46BCE0 мышь не читает)"
        );
    }
    // Контроль того же шва: Space по-прежнему пропускает.
    let cmd = scene.on_event(key(KeyCode::Space), &mut ctx);
    assert!(
        !matches!(cmd, SceneCmd::Switch(_)),
        "Space пропускает один клип — контроль, что окно ввода вообще живо"
    );
}

#[test]
fn space_press_advances_exactly_one_clip_and_repeat_is_ignored() {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    let mut scene = films();
    // Обычное нажатие Space: следующий клип, но ещё НЕ конец очереди (не Switch).
    let cmd = scene.on_event(key(KeyCode::Space), &mut ctx);
    assert!(
        !matches!(cmd, SceneCmd::Switch(_)),
        "Space пропускает один клип (46C2CC), а не весь список"
    );
    // Autorepeat того же Space ничего не делает.
    let cmd = scene.on_event(
        UiEvent::Key {
            code: KeyCode::Space,
            state: UiElementState::Pressed,
            repeat: true,
        },
        &mut ctx,
    );
    assert!(
        matches!(cmd, SceneCmd::Continue),
        "autorepeat не должен пропускать клипы"
    );
    // Отпускание клавиши — тоже не событие пропуска.
    let cmd = scene.on_event(
        UiEvent::Key {
            code: KeyCode::Space,
            state: UiElementState::Released,
            repeat: false,
        },
        &mut ctx,
    );
    assert!(
        matches!(cmd, SceneCmd::Continue),
        "отпускание клавиши не пропускает клип"
    );
}
