//! Boot orchestration: guard → config → boot plan → intro films → main menu.
use crate::core::boot::{BootPlan, Route};
use crate::core::cli::LaunchOptions;
use crate::core::config::SystemConfig;
use crate::shell::instance::InstanceGuard;
use crate::shell::scenes::{FilmScene, MenuScene};
use crate::shell::Assets;
use skin_ui::scene::{FrameSource, SceneNode};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use skin_ui::window::WindowPolicy;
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

fn window_policy(options: &LaunchOptions, config: &SystemConfig) -> WindowPolicy {
    let fullscreen = options.fullscreen.unwrap_or(!config.video().windowed);
    WindowPolicy {
        initial_size: (1280, 720),
        logical_canvas: (800, 600),
        resizable: true,
        transparent: false,
        fullscreen,
    }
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
    let config = SystemConfig::load(&assets.base);
    let policy = window_policy(&options, &config);
    let plan = BootPlan::from(&options);
    if plan.route == Route::IntoGame {
        eprintln!("kdr: -level/-load requested; gameplay is Milestone 2 — showing menu");
    }

    let menu = SceneNode::Canvas(Box::new(MenuScene::open(assets.clone(), "MainMenu")));
    let initial = if plan.films.is_empty() {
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
            SceneNode::Canvas(Box::new(FilmScene::from_sources(sources, menu)))
        }
    };

    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    match skin_ui::audio::CpalSoundPlayer::new() {
        Some(sound) => skin_ui::window::run_scenes(initial, text, sound, policy),
        None => skin_ui::window::run_scenes(initial, text, skin_ui::audio::SilentPlayer, policy),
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

    #[test]
    fn window_policy_uses_cli_override_or_system_video_windowed_flag() {
        let windowed = SystemConfig::parse("system.video.windowed 1\n");
        let fullscreen = SystemConfig::parse("system.video.windowed 0\n");
        let expected = |fullscreen| WindowPolicy {
            initial_size: (1280, 720),
            logical_canvas: (800, 600),
            resizable: true,
            transparent: false,
            fullscreen,
        };

        assert_eq!(
            window_policy(&LaunchOptions::default(), &windowed),
            expected(false)
        );
        assert_eq!(
            window_policy(&LaunchOptions::default(), &fullscreen),
            expected(true)
        );
        let fs = LaunchOptions::from_args(["-fs".to_owned()]);
        let windowed_flag = LaunchOptions::from_args(["-windowed".to_owned()]);
        assert_eq!(window_policy(&fs, &windowed), expected(true));
        assert_eq!(window_policy(&windowed_flag, &fullscreen), expected(false));
    }
}
