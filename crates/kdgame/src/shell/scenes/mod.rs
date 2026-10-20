//! Сцены запуска и меню поверх `skin_ui` + `video`.

use crate::core::boot::{next_menu, MenuAction, Transition};
use crate::core::config::{registry, registry_snapshot, SystemConfig};
use crate::data::clip::ClipSource;
use crate::data::str_res::StringTable;
pub use crate::data::vfs::Assets;
use crate::level::scene::{DebugOptions, GameScene};
use crate::logic::saves;
use crate::shell::credits_roll::CreditsRoll;
use crate::shell::loading_screen::LoadingScene;
use crate::shell::menu::{Screen, Widget, WidgetKind};
use crate::shell::options_screen::{OptionsMode, OptionsOutcome, OptionsScreenView};
use crate::shell::question_box::{Answer, QuestionBox};
use crate::shell::video_menu::{VideoMenuImpView, VideoOutcome};
use skin_ui::raster::Canvas;
use skin_ui::scene::{
    FrameSource, Scene, SceneCmd, SceneCtx, SceneNode, UiElementState, UiEvent, VideoWidget,
};
use skin_ui::widget::{Hotspot, HotspotImages, HotspotSounds, HotspotState, Rect};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;
use winit::keyboard::KeyCode;

mod ambient;
mod exit_question;
mod film;
mod film_list;
mod menu;
mod port_link;
mod saveload;
#[cfg(test)]
mod tests;
mod version_line;
mod widget_sounds;

pub(crate) use self::ambient::*;
pub use self::film::*;
pub use self::menu::*;
pub(crate) use self::widget_sounds::*;

/// Имя блока `interface.seng` с темой ГЛАВНОГО МЕНЮ — `"MAINMENU"` (`sounds/themes/nightcity.ogg`, `repeat`). Играется из [`MenuScene::open`] ≙ `sub_47A8D0` (`{ДАН}` файл, `{ПСК 0x47A8D0}` вызов).
pub const MENU_THEME: &str = "MAINMENU";

/// Имя блока `interface.seng` с темой титров — `"CREDITS"` (`sounds/themes/title01.ogg`, `repeat`). Играется на показе `CreditsMenu` ≙ `sub_477050(1)`.
pub const CREDITS_THEME: &str = "CREDITS";

/// Ключ вопроса выхода главного меню — `sub_4799F0` читает именно `mm_quit` (а НЕ `mm_exitfromgame`, который несёт вопрос выхода игрового `OptionsDlg`, [`crate::shell::options_screen::EXIT_QUESTION_KEY`]): два разных вопроса у двух разных отправителей, и сводить их в один ключ — выдумка.
const MENU_EXIT_QUESTION_KEY: &str = "mm_quit";
