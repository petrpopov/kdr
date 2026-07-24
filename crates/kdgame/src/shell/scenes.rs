//! Boot/menu scenes built on `skin_ui` + `video`.
use skin_ui::raster::Canvas;
use skin_ui::scene::{FrameSource, Scene, SceneCmd, SceneCtx, UiEvent, VideoWidget};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::Duration;

/// The shipped game-data layout under a ParadiseCrackedRemaster installation.
pub struct Assets {
    pub base: PathBuf,
}

impl Assets {
    pub fn new(base: PathBuf) -> Self {
        Self { base }
    }

    fn scripts(&self) -> PathBuf {
        self.base.join("Data_unpacked/kdr_scripts/Scripts")
    }

    /// `interface/<Name>.txt` screen definition.
    pub fn screen_file(&self, name: &str) -> PathBuf {
        self.scripts().join("interface").join(format!("{name}.txt"))
    }

    /// Resolve a path referenced by interface TSV: scripts-root first, game-root fallback.
    pub fn asset(&self, rel: &str) -> PathBuf {
        let scripts_path = self.scripts().join(rel);
        if scripts_path.exists() {
            scripts_path
        } else {
            self.base.join(rel)
        }
    }

    /// Logical boot-film name → offline-transcoded H.264 stream beside the original Bink.
    pub fn film(&self, name: &str) -> PathBuf {
        self.base.join("Video").join(format!("{name}.h264"))
    }

    /// Menu-widget `.bik` reference → its offline-transcoded `.h264` sibling.
    pub fn clip(&self, rel: &str) -> PathBuf {
        let h264 = rel
            .strip_suffix(".bik")
            .or_else(|| rel.strip_suffix(".BIK"))
            .unwrap_or(rel)
            .to_owned()
            + ".h264";
        self.asset(&h264)
    }
}

/// Plays a queue of video sources full-screen. Any key or mouse press skips the current film.
pub struct FilmScene {
    current: VideoWidget,
    queue: VecDeque<Box<dyn FrameSource>>,
    next: Option<Box<dyn Scene>>,
}

impl FilmScene {
    pub fn from_sources(mut sources: Vec<Box<dyn FrameSource>>, next: Box<dyn Scene>) -> Self {
        assert!(
            !sources.is_empty(),
            "FilmScene requires at least one video source"
        );
        let first = sources.remove(0);
        Self {
            current: VideoWidget::new(first, (0, 0, 800, 600)),
            queue: sources.into(),
            next: Some(next),
        }
    }

    fn advance(&mut self) -> SceneCmd {
        match self.queue.pop_front() {
            Some(source) => {
                self.current = VideoWidget::new(source, (0, 0, 800, 600));
                SceneCmd::Redraw
            }
            None => SceneCmd::Switch(
                self.next
                    .take()
                    .expect("FilmScene advanced after switching away"),
            ),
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
            UiEvent::Key(_) | UiEvent::MouseDown => self.advance(),
            _ => SceneCmd::Continue,
        }
    }

    fn render(&mut self, _ctx: &mut SceneCtx) -> Canvas {
        let mut canvas = Canvas::new(800, 600);
        self.current.composite(&mut canvas);
        canvas
    }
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
    fn film_scene_switches_when_queue_drains() {
        let mut film = FilmScene::from_sources(vec![Box::new(OneFrame)], Box::new(EmptyScene));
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
}
