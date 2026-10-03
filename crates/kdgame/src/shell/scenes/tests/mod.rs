use super::*;
use skin_ui::raster::Canvas;
use skin_ui::scene::{FrameSource, Scene, SceneCmd, SceneCtx};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::time::Duration;

mod film_list_and_credits;
mod film_scene_and_ambient;
mod menu_and_clicks;

struct OneFrame;

impl FrameSource for OneFrame {
    fn next_rgba(&mut self, _dt: Duration) -> Option<(&[u8], u32, u32)> {
        Some((&[0, 0, 0, 255], 1, 1))
    }

    fn finished(&self) -> bool {
        true
    }
}

struct EmptyScene;

impl Scene for EmptyScene {
    fn render(&mut self, _ctx: &mut SceneCtx) -> Canvas {
        Canvas::new(800, 600)
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}

fn key_press() -> UiEvent {
    press(KeyCode::Escape)
}

fn press(code: KeyCode) -> UiEvent {
    UiEvent::Key {
        code,
        state: UiElementState::Pressed,
        repeat: false,
    }
}

fn auto_repeat(code: KeyCode) -> UiEvent {
    UiEvent::Key {
        code,
        state: UiElementState::Pressed,
        repeat: true,
    }
}

// -- The click that a jittering hand used to kill -----------------------------------------
//
// ⛔ P0, found by playing rather than by testing: in the shipped build NO menu button did
// anything, `exit` included. They lit up on hover and drew pressed, and the click was lost.
// `MenuScene::on_event` passed a hard-coded `false` for "is the button down" on every
// `MouseMove`, and `Hotspot::on_mouse` recomputes its whole state from `(inside, down)` — so the
// pixel of tremor every real hand produces between press and release put the button back into
// `Hover`, and `on_release` fires only out of `Pressed`.
//
// 1876 green tests missed it because every one of them clicks the way no human can: `MouseDown`
// immediately followed by `MouseUp`, with no move in between. The tests below always move.

struct TestCtx {
    sound: skin_ui::audio::SilentPlayer,
    text: TextRenderer,
}

impl TestCtx {
    fn new() -> Self {
        Self {
            sound: skin_ui::audio::SilentPlayer,
            text: TextRenderer::from_bytes(BUNDLED_FONT),
        }
    }
    fn ctx(&self) -> SceneCtx<'_> {
        SceneCtx {
            sound: &self.sound,
            text: &self.text,
            present: None,
        }
    }
}

/// A menu carrying exactly one button, `options`, at `100,100 .. 200,140`. Synthetic on
/// purpose: the defect is in the event plumbing, so these tests must run whether or not the
/// game tree is mounted. The action is `Options` (not `exit`) since a synthetic tree
/// cannot build the exit QUESTION, so an `exit` button fires nothing observable here — while
/// `Options` switches the active form, which is the same fire/no-fire edge these tests chase.
fn menu_with_one_options_button() -> MenuScene {
    let assets = std::rc::Rc::new(Assets::new("/nonexistent".into()));
    let mut menu = MenuScene::open(assets, "MainMenu", SystemConfig::default());
    assert!(menu.hotspots.is_empty(), "no data, no buttons of its own");
    menu.hotspots.push(Hotspot::new(
        Rect::new(100, 100, 200, 140),
        HotspotImages::default(),
        HotspotSounds::default(),
        MenuAction::Options,
    ));
    menu
}

/// Приёмник ручного Present'а: считает кадры и берёт с каждого дешёвый отпечаток.
///
/// Отпечаток, а не сам холст: 800×600×4 байта на кадр × десять кадров — 19 МБ ради ответа
/// «а кадры вообще разные?». Сумма пикселей на этот вопрос отвечает, а весит восемь байт.
struct Recorder {
    frames: Vec<FramePrint>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct FramePrint {
    size: (u32, u32),
    corner: u32,
    fingerprint: u64,
}

impl skin_ui::scene::Presenter for Recorder {
    fn present(&mut self, canvas: &Canvas) {
        self.frames.push(FramePrint {
            size: (canvas.w, canvas.h),
            corner: canvas.get(0, 0),
            fingerprint: canvas.px.iter().fold(0u64, |acc, pixel| {
                acc.wrapping_mul(31).wrapping_add(*pixel as u64)
            }),
        });
    }
}

fn shipped_game_dir() -> Option<std::path::PathBuf> {
    let base = crate::test_support::paths::game_dir();
    base.exists().then_some(base)
}

/// ⛔ Реестр настроек ПРОЦЕССНЫЙ (у оригинала `dword_70D90C` — тоже один на процесс), а
/// `cargo test` гоняет тесты параллельно в ОДНОМ процессе. Каждый тест, который его засевает,
/// обязан держать этот замок.
///
/// Поймано на живом дереве, а не выведено: `the_film_lists_own_keys_…` увидел пустой список
/// при маске `255`, потому что сосед успел переставить реестр на умолчания между засевом и
/// постройкой сцены.
static REGISTRY_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn lock_registry() -> std::sync::MutexGuard<'static, ()> {
    REGISTRY_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Прогнать маску `game.movies` через процессный реестр — единственный источник, из которого
/// [`MenuScene::load_active`] её читает.
///
/// ⛔ Порядок как у соседнего теста настроек: сперва ТРОНУТЬ реестр, потом засеять. Иначе
/// `init_registry` уходит в ветку `OnceLock::set` и молча роняет значение, если гонку выиграл
/// первый `registry()` соседа.
fn with_movie_mask(mask: i64) -> SystemConfig {
    let _ = registry();
    let config = SystemConfig::parse(&format!("game.movies \"{mask}\"\r\n"));
    crate::core::config::init_registry(config.clone());
    config
}

/// Рендерить захват, пока в смеси не появится звук (команды применяются в render).
/// Пауза между блоками — стриминг-поток темы наполняет буфер асинхронно
/// (`sync_channel(4)`), без паус рендер обгоняет наполнение и даёт ложную тишину.
fn capture_audible(capture: &muffle::CaptureHandle) -> bool {
    for _ in 0..600 {
        std::thread::sleep(Duration::from_millis(4));
        if capture
            .render_block(2048)
            .iter()
            .any(|sample| sample.abs() > 0.05)
        {
            return true;
        }
    }
    false
}

/// Рендерить захват после мьюта: сперва прогнать очередь команд (мьют применяется в
/// render, не мгновенно), затем окно проверки. Живость потока доказана ЗАРАНЕЕ —
/// `capture_audible` прямо перед этим; молчать смесь может только от мьюта.
fn capture_silent(capture: &muffle::CaptureHandle) -> bool {
    for _ in 0..12 {
        std::thread::sleep(Duration::from_millis(4));
        capture.render_block(2048);
    }
    (0..24).all(|_| {
        std::thread::sleep(Duration::from_millis(4));
        !capture
            .render_block(2048)
            .iter()
            .any(|sample| sample.abs() > 1e-4)
    })
}

// музыка главного меню и титров ----------------------------------------------
//
// Оригинал: конструктор оболочки меню (`sub_477860`) зовёт `sub_47A8D0` — создать
// `IThemeSession` и сыграть блок `"MAINMENU"` из `interface.seng` (nightcity.ogg,
// `repeat`). Подформы (`GameMenu`/`OptionsMenu`/`VideoMenu`) тему не трогают. Показ
// титров (`sub_477050(1)`) играет `"CREDITS"` (title01.ogg), уход с титров
// (`sub_477050(0)`) сессию уничтожает — MAINMENU после титров НЕ возобновляется
// (поле `MenuMgr+0x60` внутри жизни меню никем не обнуляется). Вход в игру
// (`sub_630350`) останавливает тему парой create/destroy сессии. Разведка —
// `recon/annotations/kdgame-kdr126.jsonl`.

/// Аудио-риг для меню-тестов: temp dir + оба меню-блока. Синглтон процессный —
/// под общим замком [`crate::test_support::audio_singleton`].
fn menu_theme_rig() -> (std::path::PathBuf, muffle::CaptureHandle) {
    let dir = std::env::temp_dir().join(format!(
        "kdgame-menu-theme-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .subsec_nanos()
    ));
    std::fs::create_dir_all(dir.join("sounds")).unwrap();
    std::fs::write(
        dir.join("sounds").join("tone.wav"),
        muffle::testutil::wav_i16(44100, 2, &vec![9000i16; 44100 * 2]),
    )
    .unwrap();
    let format = muffle::pcm::AudioFormat {
        rate: 44100,
        channels: 2,
    };
    let (backend, capture) = muffle::CaptureBackend::new(format);
    muffle::Sound::init(
        Box::new(backend),
        std::sync::Arc::new(muffle::DirSource::new(&dir)),
    )
    .expect("audio engine starts");
    muffle::Sound::with(|s| {
        s.load_script(
            "theme MAINMENU { repeat; file \"sounds/tone.wav\"; } \
                 theme CREDITS { repeat; file \"sounds/tone.wav\"; }",
        )
        .unwrap()
    });
    (dir, capture)
}

fn playing_theme() -> Option<String> {
    muffle::Sound::with(|s| s.debug_theme_name()).flatten()
}

// звук роликов ---------------------------------------------------------------
//
// У оригинала дорожку `.bik` играет сам Bink своим DirectSound-буфером, МИМО ISound —
// поэтому в порту дорожка `<stem>.ogg` идёт корневой группой 0 и стопится вместе с
// роликом (финал или скип). `[ДАН]`: у всех 8 Video/*.bik дорожка 1 и рядом лежит
// .ogg; у binks-kdr/*.bik дорожек 0 — петли меню идут через WidgetKind::Video, немые.

fn film_audio_rig() -> (std::path::PathBuf, muffle::CaptureHandle) {
    let dir = std::env::temp_dir().join(format!(
        "kdgame-film-audio-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .subsec_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("film.wav"),
        muffle::testutil::wav_i16(44100, 2, &vec![9000i16; 44100 * 4]),
    )
    .unwrap();
    let format = muffle::pcm::AudioFormat {
        rate: 44100,
        channels: 2,
    };
    let (backend, capture) = muffle::CaptureBackend::new(format);
    muffle::Sound::init(
        Box::new(backend),
        std::sync::Arc::new(muffle::DirSource::new(&dir)),
    )
    .expect("audio engine starts");
    (dir, capture)
}

// -- W5g: амбиент главного меню (noise.txt / thunder.txt) -----------------------------------

/// CP1251-фикстура того же граммата, что шипнутые файлы: заголовок, сэмплы с висячим
/// TAB, обрыв на пустом имени.
fn ambient_table(header: &str, rows: &[&str]) -> Vec<u8> {
    let mut text = format!("{header}\r\n");
    for row in rows {
        text.push_str(row);
        text.push_str("\r\n");
    }
    crate::logic::table::encode_cp1251(&text)
}
