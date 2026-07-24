//! Headless wiring gate against the real unpacked game data: the boot-critical MainMenu definition
//! parses and every image/video used by that visible milestone path resolves without a window.
use kdgame::core::menu::{Screen, WidgetKind};
use kdgame::shell::scenes::Assets;
use std::path::{Path, PathBuf};

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"))
}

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
            WidgetKind::Video { clip, .. } => {
                assert_asset(&assets.clip(clip), name, &widget.name);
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
