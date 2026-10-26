//! Интерфейс сцены: экраны, оверлей, меню, журнал, торговля, окна сообщений.

mod autosave;
mod backpack_sort;
mod cutscene_skip;
pub(in crate::level::scene) mod ground_scroll;
mod helper_window;
mod hero_info;
mod hud_icons;
mod hud_state;
mod implant_extraction;
mod ingame_menu;
mod inventory_clicks;
mod inventory_layout;
mod journal;
mod map_banner;
mod messages;
mod object_labels;
mod overlay;
mod say_window;
mod screen_click;
mod screens;
mod stats_overlay;
mod textbox_scroll;
mod trade;
mod widgets;

pub(in crate::level::scene) use self::autosave::Autosave;
pub(in crate::level::scene) use self::helper_window::HelperForm;
#[cfg_attr(
    not(feature = "internals"),
    expect(unused_imports, reason = "публичный путь для тестов и harness")
)]
pub use self::helper_window::HelperWindowView;
pub(in crate::level::scene) use self::implant_extraction::*;
pub(in crate::level::scene) use self::journal::*;
#[cfg(test)]
pub(in crate::level::scene) use self::map_banner::BannerStyle;
pub(in crate::level::scene) use self::map_banner::MapBanner;
pub(in crate::level::scene) use self::messages::*;
#[cfg(test)]
pub(in crate::level::scene) use self::object_labels::{
    OTHER as OBJECT_LABEL_OTHER, PLOT as OBJECT_LABEL_PLOT,
};
pub(in crate::level::scene) use self::screens::*;
pub(in crate::level::scene) use self::stats_overlay::StatsOverlay;
pub use self::trade::*;
pub use self::widgets::*;
