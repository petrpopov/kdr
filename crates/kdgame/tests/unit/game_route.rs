use kdgame::core::boot::{BootPlan, GameRoute, Route};
use kdgame::core::cli::LaunchOptions;
use kdgame::core::config::SystemConfig;
use kdgame::data::Assets;
use kdgame::level::assets::AssetError;
use kdgame::level::scene::{DebugOptions, GameLoadError, GameScene, LevelSource, LoadRequest};
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{SceneCtx, SceneNode, UiElementState, UiEvent, UiMouseButton};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use winit::keyboard::KeyCode;

static NEXT_FIXTURE: AtomicUsize = AtomicUsize::new(0);

struct Fixture {
    base: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let base = std::env::temp_dir().join(format!(
            "kdr-game-route-{}-{}",
            std::process::id(),
            NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&base).expect("fixture directory");
        Self { base }
    }

    fn write(&self, logical: &str, content: &[u8]) {
        let path = self.base.join(logical);
        fs::create_dir_all(path.parent().expect("fixture parent")).expect("fixture parents");
        fs::write(path, content).expect("fixture file");
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}

fn options(args: &[&str]) -> LaunchOptions {
    LaunchOptions::from_args(args.iter().map(ToString::to_string))
}

#[test]
fn new_game_resolves_startlevel_from_real_asset_api() {
    let fixture = Fixture::new();
    fixture.write("Scripts/startlevel.txt", b"\xef\xbb\xbf\r\n h_house \n");
    let assets = Rc::new(Assets::new(fixture.base.clone()));

    assert_eq!(GameScene::start_level(&assets).unwrap(), "h_house");
}

#[test]
fn direct_level_wins_over_startlevel_and_load() {
    let plan = BootPlan::from(&options(&["-level", "bar", "-load", "save1"]), &[]);
    assert_eq!(
        plan.route,
        Route::IntoGame(GameRoute::DirectLevel("bar".to_owned()))
    );
}

#[test]
fn direct_level_rejects_path_separators_and_dot_dot() {
    let fixture = Fixture::new();
    let assets = Rc::new(Assets::new(fixture.base.clone()));
    for level in ["a/b", "a\\b", "..", "house.."] {
        assert!(matches!(
            GameScene::load(assets.clone(), level),
            Err(GameLoadError::Asset(AssetError::InvalidLevelName { .. }))
        ));
    }
}

#[test]
fn load_from_bytes_does_not_reread_the_level_asset() {
    let fixture = Fixture::new();
    let assets = Rc::new(Assets::new(fixture.base.clone()));

    // The level name is absent from Assets, so an Asset error would prove that
    // GameScene ignored the caller-provided bytes and reread Maps/<name>.mllev.
    assert!(matches!(
        GameScene::load_from_bytes(assets, "missing", &[]),
        Err(GameLoadError::Document(_))
    ));
}

#[test]
fn load_route_is_explicitly_deferred_to_m8() {
    let plan = BootPlan::from(&options(&["-load", "save1"]), &[]);
    assert_eq!(
        plan.route,
        Route::IntoGame(GameRoute::DeferredLoad("save1".to_owned()))
    );
    assert_eq!(
        GameRoute::DeferredLoad("save1".to_owned()).diagnostic(),
        "save loading (-load save1) is not supported at boot yet"
    );
}

#[test]
fn load_failure_diagnostic_back_switches_to_fresh_canvas_menu() {
    let fixture = Fixture::new();
    let assets = Rc::new(Assets::new(fixture.base.clone()));
    let SceneNode::Canvas(mut diagnostic) = GameScene::open_node(
        assets,
        LoadRequest::new(LevelSource::Name("missing"))
            .debug(&DebugOptions::default())
            .config(&SystemConfig::default()),
    ) else {
        panic!("load failure must use a Canvas diagnostic scene");
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };

    let back = diagnostic.on_event(
        UiEvent::Key {
            code: KeyCode::Escape,
            state: UiElementState::Pressed,
            repeat: false,
        },
        &mut ctx,
    );
    let skin_ui::scene::SceneCmd::Switch(SceneNode::Canvas(mut menu)) = back else {
        panic!("Back must switch to a fresh Canvas MainMenu");
    };
    assert!(matches!(
        menu.on_event(
            UiEvent::Key {
                code: KeyCode::Escape,
                state: UiElementState::Pressed,
                repeat: false,
            },
            &mut ctx,
        ),
        skin_ui::scene::SceneCmd::Continue
    ));

    let assets = Rc::new(Assets::new(fixture.base.clone()));
    let SceneNode::Canvas(mut diagnostic) = GameScene::open_node(
        assets,
        LoadRequest::new(LevelSource::Name("missing"))
            .debug(&DebugOptions::default())
            .config(&SystemConfig::default()),
    ) else {
        panic!("load failure must use a Canvas diagnostic scene");
    };
    assert!(matches!(
        diagnostic.on_event(
            UiEvent::MouseButton {
                button: UiMouseButton::Right,
                state: UiElementState::Pressed,
            },
            &mut ctx,
        ),
        skin_ui::scene::SceneCmd::Switch(SceneNode::Canvas(_))
    ));
}
