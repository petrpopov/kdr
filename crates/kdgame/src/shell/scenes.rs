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

/// One interactive menu screen. Subscreens are pushed and popped inside the scene so the outer
/// winit driver remains unaware of kdgame's menu graph.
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
    stack: Vec<String>,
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
            stack: vec![screen.to_owned()],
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
        let name = self
            .stack
            .last()
            .expect("menu stack is never empty")
            .clone();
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
        match next_menu(
            self.stack.last().expect("menu stack is never empty"),
            action,
        ) {
            Transition::Push(name) => {
                self.stack.push(name.to_owned());
                self.load_active();
                SceneCmd::Redraw
            }
            Transition::Pop => {
                if self.stack.len() > 1 {
                    self.stack.pop();
                    self.load_active();
                    SceneCmd::Redraw
                } else {
                    SceneCmd::Continue
                }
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
            UiEvent::Key {
                state: UiElementState::Pressed,
                ..
            } if self.stack.len() > 1 => self.act(MenuAction::Back),
            _ => SceneCmd::Continue,
        }
    }

    fn render(&mut self, _ctx: &mut SceneCtx) -> Canvas {
        let mut canvas = Canvas::new(800, 600);
        // Фон — такая же 2D-картинка с ключом, как всё остальное (`OptionsScreen/frame.tga` держит
        // 1298 голубых пикселей по краю рамки), поэтому он кладётся ПО АЛЬФЕ на очищенный кадр, а
        // не копированием. `blit_opaque` протащил бы голубой прямо в кадр: он не смотрит альфу.
        // Чёрный — то, что у оригинала лежит в бэкбуфере под экраном меню.
        canvas.fill(0xFF00_0000);
        canvas.blit_alpha(&self.background, 0, 0);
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

fn action_for(screen: &str, name: &str) -> Option<MenuAction> {
    if screen != "MainMenu" {
        return matches!(name, "exit" | "back").then_some(MenuAction::Back);
    }
    Some(match name {
        "game" => MenuAction::NewGame,
        "options" => MenuAction::Options,
        "cinematic" | "cinematics" => MenuAction::Cinematic,
        "credits" => MenuAction::Credits,
        "exit" => MenuAction::Exit,
        _ => return None,
    })
}

fn rect_tuple(widget: &Widget) -> (i32, i32, i32, i32) {
    (
        widget.region.x0,
        widget.region.y0,
        widget.region.x1,
        widget.region.y1,
    )
}

/// Картинки меню — 2D-картинки движка, значит грузятся С КЛЮЧОМ ПРОЗРАЧНОСТИ.
///
/// [`skin_ui::tga::SOURCE_COLOR_KEY`] держит доказательство: оригинал вешает на каждую такую
/// поверхность `DDCKEY_SRCBLT` с голубым, собранным из масок формата экрана (`0x4BCA70`). Без
/// этого кнопка «ВИДЕО» приезжает сплошным голубым прямоугольником — у неё 1698 из 2650 пикселей
/// ключевые.
fn load_tga(path: &std::path::Path) -> Option<Canvas> {
    skin_ui::tga::decode_picture(&std::fs::read(path).ok()?).ok()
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
    fn menu_scene_exit_quits_and_submenu_can_pop() {
        let assets = std::rc::Rc::new(Assets::new("/nonexistent".into()));
        let mut menu = MenuScene::open(assets, "MainMenu", SystemConfig::default());

        assert!(matches!(menu.act(MenuAction::Exit), SceneCmd::Quit));
        assert!(matches!(menu.act(MenuAction::Options), SceneCmd::Redraw));
        assert!(matches!(menu.act(MenuAction::Back), SceneCmd::Redraw));
    }

    #[test]
    fn new_game_load_error_switches_to_canvas_diagnostic() {
        let assets = std::rc::Rc::new(Assets::new("/nonexistent".into()));
        let mut menu = MenuScene::open(assets, "MainMenu", SystemConfig::default());
        assert!(matches!(
            menu.act(MenuAction::NewGame),
            SceneCmd::Switch(SceneNode::Canvas(_))
        ));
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

    /// ⭐ Дефект живого прогона 2026-08-14: кнопка «ВИДЕО» приезжала сплошным голубым, и голубые
    /// полосы шли по краю рамки настроек и вокруг `ОК`/`ОТМЕНА`.
    ///
    /// Голубой — ключ прозрачности ([`skin_ui::tga::SOURCE_COLOR_KEY`]), а не цвет. Проверяем по
    /// шипнутым файлам и на СОБРАННОМ кадре: у исходных растров ключевые пиксели есть, у кадра —
    /// ни одного.
    #[test]
    fn the_real_menu_and_options_screens_render_without_one_cyan_pixel() {
        let base = std::path::PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster");
        if !base.exists() {
            return;
        }
        let assets = Assets::new(base);
        // Сначала — что чинить есть что: сырой растр кнопки на 64% состоит из ключа.
        let raw = std::fs::read(assets.asset("pictures/interface/MainMenu/video.tga")).unwrap();
        let unkeyed = skin_ui::tga::decode(&raw).unwrap();
        assert_eq!(
            unkeyed
                .px
                .iter()
                .filter(|pixel| skin_ui::tga::is_source_color_key(**pixel))
                .count(),
            1698
        );

        let mut menu = MenuScene::open(
            std::rc::Rc::new(assets),
            "MainMenu",
            SystemConfig::default(),
        );
        let sound = skin_ui::audio::SilentPlayer;
        let text = TextRenderer::from_bytes(BUNDLED_FONT);
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
        };
        for step in 0..2 {
            if step == 1 {
                assert!(matches!(menu.act(MenuAction::Options), SceneCmd::Redraw));
            }
            let frame = menu.render(&mut ctx);
            let cyan = frame
                .px
                .iter()
                .filter(|pixel| skin_ui::tga::is_source_color_key(**pixel))
                .count();
            assert_eq!(cyan, 0, "step {step}: ключ прозрачности утёк в кадр");
            // И ключевые места стали ЧЁРНЫМИ, а не дырами: единственные непрозрачные пиксели
            // кадра — чистый ноль из ещё не декодированной подложки видео-виджета, которую
            // `VideoWidget::composite` кладёт копированием (это его давняя повадка, не наша).
            assert!(frame
                .px
                .iter()
                .all(|pixel| pixel >> 24 == 0xFF || *pixel == 0));
        }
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
