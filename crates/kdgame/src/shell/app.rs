//! Boot orchestration: guard → config → boot plan → intro films → main menu.
use crate::core::boot::{BootPlan, Route};
use crate::core::cli::LaunchOptions;
use crate::core::config::SystemConfig;
use crate::shell::instance::InstanceGuard;
use crate::shell::scenes::{FilmScene, MenuScene};
use crate::shell::Assets;
use skin_ui::scene::{FrameSource, Scene};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::ffi::OsString;
use std::path::PathBuf;
use std::rc::Rc;
use video::Openh264Source;

fn resolve_base_dir(configured: Option<OsString>, current: PathBuf) -> PathBuf {
    configured.map(PathBuf::from).unwrap_or(current)
}

fn base_dir() -> PathBuf {
    resolve_base_dir(
        std::env::var_os("KDR_GAME_DIR"),
        std::env::current_dir().unwrap_or_default(),
    )
}

pub fn run() -> i32 {
    let options = LaunchOptions::from_env();
    let _instance = match InstanceGuard::acquire() {
        Some(guard) => guard,
        None => {
            eprintln!("kdr: another instance is already running");
            return 1;
        }
    };

    let assets = Rc::new(Assets::new(base_dir()));
    let _config = SystemConfig::load(&assets.base);
    let plan = BootPlan::from(&options);
    if plan.route == Route::IntoGame {
        eprintln!("kdr: -level/-load requested; gameplay is Milestone 2 — showing menu");
    }

    let menu: Box<dyn Scene> = Box::new(MenuScene::open(assets.clone(), "MainMenu"));
    let initial: Box<dyn Scene> = if plan.films.is_empty() {
        menu
    } else {
        let sources: Vec<Box<dyn FrameSource>> = plan
            .films
            .iter()
            .filter_map(|name| {
                Openh264Source::open(&assets.film(name))
                    .map(|source| Box::new(source) as Box<dyn FrameSource>)
            })
            .collect();
        if sources.is_empty() {
            menu
        } else {
            Box::new(FilmScene::from_sources(sources, menu))
        }
    };

    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    match skin_ui::audio::CpalSoundPlayer::new() {
        Some(sound) => skin_ui::window::run_scenes(initial, text, sound, (800, 600)),
        None => {
            skin_ui::window::run_scenes(initial, text, skin_ui::audio::SilentPlayer, (800, 600))
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_game_dir_wins_over_current_directory() {
        assert_eq!(
            resolve_base_dir(
                Some(std::ffi::OsString::from("/mounted/game")),
                std::path::PathBuf::from("/cwd"),
            ),
            std::path::PathBuf::from("/mounted/game")
        );
    }
}
