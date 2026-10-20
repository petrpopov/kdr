//! Слой ОС и вывода на экран — строится поверх skin_ui.
pub mod app;
pub mod credits_roll;
pub mod double_click;
pub mod instance;
pub mod live_settings;
pub mod loading_screen;
pub mod menu;
pub mod options_screen;
pub mod question_box;
pub mod scenes;
pub mod video_menu;

/// Ширина холста меню в знаковых пикселях раскладки: [`crate::core::consts::CANVAS_WIDTH`].
pub(crate) const SCREEN_WIDTH: i32 = crate::core::consts::CANVAS_WIDTH as i32;
/// Высота холста меню в знаковых пикселях раскладки: [`crate::core::consts::CANVAS_HEIGHT`].
pub(crate) const SCREEN_HEIGHT: i32 = crate::core::consts::CANVAS_HEIGHT as i32;
