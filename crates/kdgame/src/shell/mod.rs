//! Слой ОС и вывода на экран — строится поверх skin_ui.
pub mod app;
pub mod credits_roll;
pub mod double_click;
pub mod instance;
pub mod loading_screen;
pub mod menu;
pub mod options_screen;
pub mod question_box;
pub mod scenes;
pub mod video_menu;

/// Совместимые пути: VFS переехал в слой `data` (`data::vfs`).
pub use crate::data::Assets;
pub mod assets {
    pub use crate::data::vfs::*;
}
