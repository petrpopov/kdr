//! Headless wiring gate against the real unpacked game data: the boot-critical MainMenu definition
//! parses and every image/video used by that visible milestone path resolves without a window.
use crate::common::game_dir;
use kdgame::shell::menu::{Screen, WidgetKind};
use kdgame::shell::scenes::Assets;
use std::path::Path;

fn assert_asset(path: &Path, screen: &str, widget: &str) {
    assert!(
        path.is_file(),
        "{screen}/{widget}: unresolved asset {}",
        path.display()
    );
}

#[test]
fn milestone_screen_assets_resolve() {
    let base = game_dir();
    if !base.exists() {
        return;
    }
    let assets = Assets::new(base);
    let name = "MainMenu";
    let text = std::fs::read_to_string(assets.screen_file(name))
        .unwrap_or_else(|error| panic!("{name}: {error}"));
    let screen = Screen::parse(&text).unwrap_or_else(|error| panic!("{name}: {error:?}"));
    if let Some(background) = &screen.background {
        assert_asset(&assets.asset(background), name, "background");
    }
    for widget in &screen.widgets {
        match &widget.kind {
            WidgetKind::Button { images, .. } => {
                for image in images.iter().filter(|path| !path.is_empty()) {
                    assert_asset(&assets.asset(image), name, &widget.name);
                }
            }
            WidgetKind::Image { image } | WidgetKind::Link { image, .. } => {
                assert_asset(&assets.asset(image), name, &widget.name);
            }
            // Ролик — `.h264`, который делает `tools/transcode_videos.sh`, а не поставка игры.
            WidgetKind::Video { clip, .. } => {
                if crate::common::paths::transcoded_videos_available() {
                    assert_asset(&assets.clip(clip), name, &widget.name);
                }
            }
            WidgetKind::Static { images, .. } => {
                for image in images {
                    assert_asset(&assets.asset(image), name, &widget.name);
                }
            }
            WidgetKind::Slider { track, .. } if !track.is_empty() => {
                assert_asset(&assets.asset(track), name, &widget.name);
            }
            WidgetKind::Slider { .. } | WidgetKind::Unknown => {}
        }
    }
}
