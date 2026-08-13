//! Boot/menu scenes built on `skin_ui` + `video`.
use crate::core::boot::{next_menu, MenuAction, Transition};
use crate::core::config::SystemConfig;
use crate::core::menu::{Screen, Widget, WidgetKind};
use crate::level::scene::GameScene;
use crate::logic::str_res::StringTable;
pub use crate::shell::assets::Assets;
use skin_ui::raster::Canvas;
use skin_ui::scene::{
    FrameSource, Scene, SceneCmd, SceneCtx, SceneNode, UiElementState, UiEvent, VideoWidget,
};
use skin_ui::widget::{Hotspot, HotspotImages, HotspotSounds, Rect};
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::Duration;
use video::Openh264Source;

/// Plays a queue of video sources full-screen. Any key or mouse press skips the current film.
pub struct FilmScene {
    current: VideoWidget,
    queue: VecDeque<Box<dyn FrameSource>>,
    next: Option<FilmNext>,
}

enum FilmNext {
    Ready(SceneNode),
    Deferred(Box<dyn FnOnce() -> SceneNode>),
}

impl FilmScene {
    pub fn from_sources(mut sources: Vec<Box<dyn FrameSource>>, next: SceneNode) -> Self {
        assert!(
            !sources.is_empty(),
            "FilmScene requires at least one video source"
        );
        let first = sources.remove(0);
        Self {
            current: VideoWidget::new(first, (0, 0, 800, 600)),
            queue: sources.into(),
            next: Some(FilmNext::Ready(next)),
        }
    }

    /// Defers a potentially expensive route target (such as CPU level preparation) until every
    /// intro film has completed or been skipped. The factory is consumed exactly once.
    pub fn from_sources_deferred<F>(mut sources: Vec<Box<dyn FrameSource>>, next: F) -> Self
    where
        F: FnOnce() -> SceneNode + 'static,
    {
        assert!(
            !sources.is_empty(),
            "FilmScene requires at least one video source"
        );
        let first = sources.remove(0);
        Self {
            current: VideoWidget::new(first, (0, 0, 800, 600)),
            queue: sources.into(),
            next: Some(FilmNext::Deferred(Box::new(next))),
        }
    }

    fn advance(&mut self) -> SceneCmd {
        match self.queue.pop_front() {
            Some(source) => {
                self.current = VideoWidget::new(source, (0, 0, 800, 600));
                SceneCmd::Redraw
            }
            None => {
                let next = match self
                    .next
                    .take()
                    .expect("FilmScene advanced after switching away")
                {
                    FilmNext::Ready(scene) => scene,
                    FilmNext::Deferred(factory) => factory(),
                };
                SceneCmd::Switch(next)
            }
        }
    }
}

impl Scene for FilmScene {
    fn tick(&mut self, dt: Duration, _ctx: &mut SceneCtx) -> SceneCmd {
        self.current.tick(dt);
        if self.current.finished() {
            self.advance()
        } else {
            SceneCmd::Redraw
        }
    }

    fn on_event(&mut self, event: UiEvent, _ctx: &mut SceneCtx) -> SceneCmd {
        match event {
            UiEvent::Key {
                state: UiElementState::Pressed,
                ..
            }
            | UiEvent::MouseDown => self.advance(),
            _ => SceneCmd::Continue,
        }
    }

    fn render(&mut self, _ctx: &mut SceneCtx) -> Canvas {
        let mut canvas = Canvas::new(800, 600);
        self.current.composite(&mut canvas);
        canvas
    }
}

/// One interactive menu screen. The whole menu graph lives inside the scene, so the outer winit
/// driver remains unaware of it. Like `MenuMgr` in the original, this holds no stack: exactly one
/// form is active and switching is `MenuMgr::SetActiveForm(name)` (`sub_47B240`).
pub struct MenuScene {
    assets: Rc<Assets>,
    /// The settings this session started with (`shell::app::run` reads `system.cfg` exactly once),
    /// carried here so the "Play" transition below can hand it on to [`GameScene::load_node`] --
    /// see [`crate::level::scene::GameScene::system_config`]'s own field doc for why this must not
    /// be re-read off disk.
    system_config: SystemConfig,
    /// `str_res.txt`, loaded once: the original resolves a widget's `tip` KEY into text at LOAD
    /// time (`sub_48C2B0` -> `sub_5230E0`), not when the tip is shown, so the menu does too.
    strings: StringTable,
    /// Name of the currently active form, ≙ `MenuMgr`'s active child. Doubles as the base name of
    /// its `Scripts/interface/<name>.txt` table -- that identity is the only thing the DATA fixes
    /// about the graph; which button leads where is code (`docs/audit/recon-menu-graph.md`).
    active: String,
    background: Canvas,
    static_images: Vec<(Canvas, i32, i32)>,
    videos: Vec<VideoWidget>,
    hotspots: Vec<Hotspot<MenuAction>>,
    mouse: (i32, i32),
}

impl MenuScene {
    pub fn open(assets: Rc<Assets>, screen: &str, system_config: SystemConfig) -> Self {
        let strings = std::fs::read(assets.asset("scripts/logic/str_res.txt"))
            .ok()
            .and_then(|bytes| StringTable::parse("str_res.txt", &bytes).ok())
            .unwrap_or_default();
        let mut scene = Self {
            assets,
            system_config,
            strings,
            active: screen.to_owned(),
            background: Canvas::new(800, 600),
            static_images: Vec::new(),
            videos: Vec::new(),
            hotspots: Vec::new(),
            mouse: (0, 0),
        };
        scene.load_active();
        scene
    }

    fn load_active(&mut self) {
        let name = self.active.clone();
        // The tables are CP1251; reading them as UTF-8 fails outright on every screen carrying
        // Cyrillic, which used to leave the whole screen silently empty.
        let mut screen = std::fs::read(self.assets.screen_file(&name))
            .ok()
            .and_then(|bytes| Screen::parse_bytes(&format!("{name}.txt"), &bytes).ok())
            .unwrap_or_else(|| {
                Screen::project(
                    crate::logic::interface::Screen {
                        name: name.clone(),
                        sheet: Default::default(),
                        image: None,
                        widgets: Vec::new(),
                        anchors: Vec::new(),
                        applied_size: (
                            crate::logic::interface::BASE_WIDTH,
                            crate::logic::interface::BASE_HEIGHT,
                        ),
                    },
                    None,
                )
            });
        // ...and the tips become text right here, exactly where the loader resolves them.
        screen.model.resolve_tips(&self.strings);

        self.background = Canvas::new(800, 600);
        if let Some(background) = screen
            .background
            .as_deref()
            .and_then(|rel| load_tga(&self.assets.asset(rel)))
        {
            self.background.blit_opaque(&background, 0, 0);
        }

        self.static_images.clear();
        self.videos.clear();
        self.hotspots.clear();
        for widget in &screen.widgets {
            match &widget.kind {
                WidgetKind::Button { images, .. } => {
                    if let Some(action) = action_for(&name, &widget.name) {
                        self.hotspots
                            .push(make_hotspot(&self.assets, widget, images, action));
                    } else if let Some(image) = load_tga(&self.assets.asset(&images[0])) {
                        self.static_images
                            .push((image, widget.region.x0, widget.region.y0));
                    }
                }
                WidgetKind::Video { clip, looping } => {
                    if let Some(source) = Openh264Source::open(&self.assets.clip(clip)) {
                        self.videos.push(VideoWidget::new(
                            Box::new(source.looping(*looping)),
                            rect_tuple(widget),
                        ));
                    }
                }
                WidgetKind::Image { image } | WidgetKind::Link { image, .. } => {
                    if let Some(image) = load_tga(&self.assets.asset(image)) {
                        self.static_images
                            .push((image, widget.region.x0, widget.region.y0));
                    }
                }
                _ => {}
            }
        }
    }

    fn act(&mut self, action: MenuAction) -> SceneCmd {
        match next_menu(&self.active, action) {
            Transition::Goto(name) => {
                self.active = name.to_owned();
                self.load_active();
                SceneCmd::Redraw
            }
            Transition::Quit => SceneCmd::Quit,
            Transition::IntoGame => match GameScene::start_level(&self.assets) {
                Ok(level) => SceneCmd::Switch(GameScene::load_node(
                    self.assets.clone(),
                    &level,
                    &self.system_config,
                )),
                Err(error) => SceneCmd::Switch(GameScene::diagnostic_node(
                    self.assets.clone(),
                    error.to_string(),
                    self.system_config.clone(),
                )),
            },
            Transition::None => SceneCmd::Continue,
        }
    }
}

impl Scene for MenuScene {
    fn tick(&mut self, dt: Duration, _ctx: &mut SceneCtx) -> SceneCmd {
        for video in &mut self.videos {
            video.tick(dt);
        }
        SceneCmd::Redraw
    }

    fn on_event(&mut self, event: UiEvent, ctx: &mut SceneCtx) -> SceneCmd {
        match event {
            UiEvent::MouseMove { x, y } => {
                self.mouse = (x, y);
                for hotspot in &mut self.hotspots {
                    let effects = hotspot.on_mouse(x, y, false);
                    if effects.play_over {
                        if let Some(path) = &hotspot.sounds.mouse_over {
                            ctx.sound.play_hover(path);
                        }
                    }
                }
                SceneCmd::Redraw
            }
            UiEvent::MouseDown => {
                for hotspot in &mut self.hotspots {
                    hotspot.on_mouse(self.mouse.0, self.mouse.1, true);
                }
                SceneCmd::Redraw
            }
            UiEvent::MouseUp => {
                let mut fired = None;
                for hotspot in &mut self.hotspots {
                    let effects = hotspot.on_release(self.mouse.0, self.mouse.1);
                    if effects.play_click {
                        if let Some(path) = &hotspot.sounds.mouse_click {
                            ctx.sound.play_oneshot(path);
                        }
                    }
                    if effects.fire {
                        fired = Some(hotspot.action);
                    }
                }
                fired.map_or(SceneCmd::Redraw, |action| self.act(action))
            }
            // "Any key means back" is a port convenience, NOT something recon proved about the
            // original's key handling; it is simply skipped on the root form, as before.
            UiEvent::Key {
                state: UiElementState::Pressed,
                ..
            } if self.active != "MainMenu" => self.act(MenuAction::Back),
            _ => SceneCmd::Continue,
        }
    }

    fn render(&mut self, _ctx: &mut SceneCtx) -> Canvas {
        let mut canvas = Canvas::new(800, 600);
        canvas.blit_opaque(&self.background, 0, 0);
        for (image, x, y) in &self.static_images {
            canvas.blit_alpha(image, *x, *y);
        }
        for video in &self.videos {
            video.composite(&mut canvas);
        }
        for hotspot in &self.hotspots {
            if let Some(image) = hotspot.image() {
                canvas.blit_alpha(image, hotspot.rect.l, hotspot.rect.t);
            }
        }
        canvas
    }
}

/// A form's button-name -> action mapper, ≙ the original's per-form slot 41: `sub_476B40` for
/// `MainMenu` (whose `strcmp` literals fix the spelling of every name below -- the compared string
/// is `"cinematic"`, singular, so no plural alias belongs here), `sub_4769C0` for `GameMenu`.
///
/// A `None` here makes the widget a static picture, so every button the original keeps LIVE must
/// map -- including `multiplayer`/`training`, which lead nowhere yet still highlight and, in the
/// original, click. The port highlights them but plays nothing: [`make_hotspot`] passes
/// `HotspotSounds::default()`, so no menu button has sound at all (a standing M1 debt).
/// See [`next_menu`] and `docs/audit/recon-menu-graph.md`.
fn action_for(screen: &str, name: &str) -> Option<MenuAction> {
    match screen {
        "MainMenu" => Some(match name {
            "game" => MenuAction::Game,
            "options" => MenuAction::Options,
            "cinematic" => MenuAction::Cinematic,
            "credits" => MenuAction::Credits,
            "exit" => MenuAction::Exit,
            _ => return None,
        }),
        "GameMenu" => Some(match name {
            "new" => MenuAction::NewGame,
            "load" => MenuAction::Load,
            "multiplayer" => MenuAction::Multiplayer,
            "training" => MenuAction::Training,
            "back" => MenuAction::Back,
            _ => return None,
        }),
        _ => matches!(name, "exit" | "back").then_some(MenuAction::Back),
    }
}

fn rect_tuple(widget: &Widget) -> (i32, i32, i32, i32) {
    (
        widget.region.x0,
        widget.region.y0,
        widget.region.x1,
        widget.region.y1,
    )
}

fn load_tga(path: &std::path::Path) -> Option<Canvas> {
    skin_ui::tga::decode(&std::fs::read(path).ok()?).ok()
}

fn make_hotspot(
    assets: &Assets,
    widget: &Widget,
    images: &[String; 3],
    action: MenuAction,
) -> Hotspot<MenuAction> {
    let load = |rel: &str| {
        if rel.is_empty() {
            None
        } else {
            load_tga(&assets.asset(rel))
        }
    };
    Hotspot::new(
        Rect::new(
            widget.region.x0,
            widget.region.y0,
            widget.region.x1,
            widget.region.y1,
        ),
        HotspotImages {
            normal: load(&images[0]),
            selected: load(&images[1]),
            pressed: load(&images[2]),
            disabled: None,
        },
        HotspotSounds::default(),
        action,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use skin_ui::raster::Canvas;
    use skin_ui::scene::{FrameSource, Scene, SceneCmd, SceneCtx};
    use skin_ui::text::{TextRenderer, BUNDLED_FONT};
    use std::time::Duration;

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
    }

    #[test]
    fn assets_resolve_screens_films_and_transcoded_clips() {
        let base = std::path::PathBuf::from("/game");
        let assets = Assets::new(base.clone());

        assert_eq!(
            assets.screen_file("MainMenu"),
            base.join("Data_unpacked/kdr_scripts/Scripts/interface/MainMenu.txt")
        );
        assert_eq!(assets.film("pub_logo"), base.join("Video/pub_logo.h264"));
        assert_eq!(
            assets.clip("binks-kdr/rain.bik"),
            base.join("binks-kdr/rain.h264")
        );
    }

    #[test]
    fn assets_resolve_pack_root_and_windows_case_insensitively() {
        let root = std::env::temp_dir().join(format!(
            "kdr-assets-{}-{}",
            std::process::id(),
            std::thread::current().name().unwrap_or("asset-test")
        ));
        let actual_dir = root.join("Data_unpacked/kdr_scripts/Pictures/Interface");
        std::fs::create_dir_all(&actual_dir).unwrap();
        let actual = actual_dir.join("Button.tga");
        std::fs::write(&actual, b"test").unwrap();

        let assets = Assets::new(root.clone());
        let resolved = assets.asset("pictures/interface/button.tga");
        assert_eq!(
            std::fs::read(&resolved).unwrap(),
            b"test",
            "original VFS paths are Windows-case-insensitive and rooted at the unpacked pack"
        );

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn real_main_menu_button_resolves_across_pack_overlays() {
        let base = std::path::PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster");
        if !base.exists() {
            return;
        }
        let assets = Assets::new(base);
        assert!(
            assets
                .asset("pictures/interface/MainMenu/game.tga")
                .is_file(),
            "button art lives in kdr_pictures/datavz, not kdr_scripts"
        );
    }

    #[test]
    fn menu_scene_exit_quits_and_a_leaf_form_returns_to_main_menu() {
        let assets = std::rc::Rc::new(Assets::new("/nonexistent".into()));
        let mut menu = MenuScene::open(assets, "MainMenu", SystemConfig::default());

        assert!(matches!(menu.act(MenuAction::Exit), SceneCmd::Quit));
        assert!(matches!(menu.act(MenuAction::Options), SceneCmd::Redraw));
        assert_eq!(menu.active, "OptionsMenu");
        assert!(matches!(menu.act(MenuAction::Back), SceneCmd::Redraw));
        assert_eq!(menu.active, "MainMenu");
    }

    #[test]
    fn main_menu_game_button_opens_game_menu_instead_of_starting_a_level() {
        let assets = std::rc::Rc::new(Assets::new("/nonexistent".into()));
        let mut menu = MenuScene::open(assets, "MainMenu", SystemConfig::default());
        assert!(matches!(menu.act(MenuAction::Game), SceneCmd::Redraw));
        assert_eq!(menu.active, "GameMenu");
    }

    #[test]
    fn new_game_load_error_switches_to_canvas_diagnostic() {
        let assets = std::rc::Rc::new(Assets::new("/nonexistent".into()));
        // `new` lives on GameMenu, not MainMenu.
        let mut menu = MenuScene::open(assets, "GameMenu", SystemConfig::default());
        assert!(matches!(
            menu.act(MenuAction::NewGame),
            SceneCmd::Switch(SceneNode::Canvas(_))
        ));
    }

    #[test]
    fn the_two_button_tables_are_not_mixed() {
        assert_eq!(action_for("MainMenu", "new"), None);
        assert_eq!(action_for("GameMenu", "game"), None);
        assert_eq!(action_for("MainMenu", "game"), Some(MenuAction::Game));
        assert_eq!(action_for("GameMenu", "new"), Some(MenuAction::NewGame));
    }

    /// The two dead codes of `sub_47A1F0` still have to be BUTTONS: mapping them to `None` would
    /// demote them to static pictures and lose the highlight and the click sound.
    #[test]
    fn inert_game_menu_buttons_stay_buttons() {
        assert_eq!(
            action_for("GameMenu", "multiplayer"),
            Some(MenuAction::Multiplayer)
        );
        assert_eq!(
            action_for("GameMenu", "training"),
            Some(MenuAction::Training)
        );
        assert_eq!(action_for("GameMenu", "load"), Some(MenuAction::Load));
        assert_eq!(action_for("GameMenu", "back"), Some(MenuAction::Back));
    }

    fn key_press() -> UiEvent {
        UiEvent::Key {
            code: winit::keyboard::KeyCode::Escape,
            state: UiElementState::Pressed,
            repeat: false,
        }
    }

    /// The root form must swallow keys: on `MainMenu` there is nowhere to go back to.
    #[test]
    fn a_key_on_the_root_form_changes_nothing() {
        let assets = std::rc::Rc::new(Assets::new("/nonexistent".into()));
        let mut menu = MenuScene::open(assets, "MainMenu", SystemConfig::default());
        let sound = skin_ui::audio::SilentPlayer;
        let text = TextRenderer::from_bytes(BUNDLED_FONT);
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
        };

        assert!(matches!(
            menu.on_event(key_press(), &mut ctx),
            SceneCmd::Continue
        ));
        assert_eq!(menu.active, "MainMenu");
    }

    /// The other side of the same guard. `CreditsMenu` is the case that matters: its shipped table
    /// declares NO buttons, so this port-invented key handler is the only way out of the credits.
    #[test]
    fn a_key_on_a_sub_form_returns_to_the_main_menu() {
        let assets = std::rc::Rc::new(Assets::new("/nonexistent".into()));
        let mut menu = MenuScene::open(assets, "CreditsMenu", SystemConfig::default());
        let sound = skin_ui::audio::SilentPlayer;
        let text = TextRenderer::from_bytes(BUNDLED_FONT);
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
        };

        assert!(matches!(
            menu.on_event(key_press(), &mut ctx),
            SceneCmd::Redraw
        ));
        assert_eq!(menu.active, "MainMenu");
        // ...and once home, the very same key must stop working again.
        assert!(matches!(
            menu.on_event(key_press(), &mut ctx),
            SceneCmd::Continue
        ));
        assert_eq!(menu.active, "MainMenu");
    }

    /// The measurement behind the test above: the credits screen really has no way out by mouse.
    #[test]
    fn the_shipped_credits_screen_has_no_buttons_at_all() {
        let base = std::path::PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster");
        if !base.exists() {
            return;
        }
        let assets = std::rc::Rc::new(Assets::new(base));
        let credits = MenuScene::open(assets.clone(), "CreditsMenu", SystemConfig::default());
        assert_eq!(
            credits.hotspots.len(),
            0,
            "no way out of the credits by mouse"
        );
        // The two neighbours do have one each, so a zero above is a property of CreditsMenu and
        // not of the loader silently failing on every sub-form.
        let options = MenuScene::open(assets.clone(), "OptionsMenu", SystemConfig::default());
        assert_eq!(options.hotspots.len(), 1);
        let video = MenuScene::open(assets, "VideoMenu", SystemConfig::default());
        assert_eq!(video.hotspots.len(), 1);
    }

    #[test]
    fn real_game_menu_builds_five_buttons_including_the_inert_pair() {
        let base = std::path::PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster");
        if !base.exists() {
            return;
        }
        let menu = MenuScene::open(
            std::rc::Rc::new(Assets::new(base)),
            "GameMenu",
            SystemConfig::default(),
        );
        assert_eq!(menu.hotspots.len(), 5);
        assert!(menu
            .hotspots
            .iter()
            .any(|hotspot| hotspot.action == MenuAction::Multiplayer));
        assert!(menu
            .hotspots
            .iter()
            .any(|hotspot| hotspot.action == MenuAction::Training));
    }

    #[test]
    fn real_main_menu_builds_five_buttons_and_five_video_decorations() {
        let base = std::path::PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster");
        if !base.exists() {
            return;
        }
        let menu = MenuScene::open(
            std::rc::Rc::new(Assets::new(base)),
            "MainMenu",
            SystemConfig::default(),
        );
        assert_eq!(menu.hotspots.len(), 5);
        assert_eq!(menu.videos.len(), 5);
        assert!(menu.hotspots.iter().all(|hotspot| {
            hotspot.images.normal.is_some()
                && hotspot.images.selected.is_some()
                && hotspot.images.pressed.is_some()
        }));
    }

    #[test]
    fn film_scene_switches_when_queue_drains() {
        let mut film = FilmScene::from_sources(
            vec![Box::new(OneFrame)],
            SceneNode::Canvas(Box::new(EmptyScene)),
        );
        let sound = skin_ui::audio::SilentPlayer;
        let text = TextRenderer::from_bytes(BUNDLED_FONT);
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
        };

        assert!(matches!(
            film.tick(Duration::from_millis(100), &mut ctx),
            SceneCmd::Switch(_)
        ));
    }

    #[test]
    fn deferred_film_target_is_created_once_only_after_the_final_film() {
        let calls = std::rc::Rc::new(std::cell::Cell::new(0));
        let factory_calls = calls.clone();
        let mut film = FilmScene::from_sources_deferred(
            vec![Box::new(OneFrame), Box::new(OneFrame)],
            move || {
                factory_calls.set(factory_calls.get() + 1);
                SceneNode::Canvas(Box::new(EmptyScene))
            },
        );
        let sound = skin_ui::audio::SilentPlayer;
        let text = TextRenderer::from_bytes(BUNDLED_FONT);
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
        };

        assert_eq!(
            calls.get(),
            0,
            "construction must not load the route target"
        );
        assert!(matches!(
            film.tick(Duration::from_millis(100), &mut ctx),
            SceneCmd::Redraw
        ));
        assert_eq!(
            calls.get(),
            0,
            "intermediate films must not load the route target"
        );
        assert!(matches!(
            film.tick(Duration::from_millis(100), &mut ctx),
            SceneCmd::Switch(SceneNode::Canvas(_))
        ));
        assert_eq!(calls.get(), 1, "final film creates the target exactly once");
    }
}
