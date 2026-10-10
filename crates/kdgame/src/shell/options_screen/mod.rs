//! `OptionsScreen` — диалог настроек: четыре вкладки, пятнадцать флажков, десять ползунков,
//! `ok`/`cancel`, на CPU-растре.
//!
//! Арифметика настроек — в [`crate::logic::options`] (25-записный `OptionsWrapper`, оба
//! направления, квантователь); здесь ВИД (геометрия, арт, hit-test) и побочные эффекты трёх кнопок.
//! `OptionsScreen` — ДОЧЕРНИЙ диалог внутри `OptionsMenu` (`OptionsMenu.txt` — подложка); три
//! режима из `sub_4807E0`. `Scripts/interface/OptionsScreen.txt` — лист `0,0,471,420` с `frame.tga`
//! и **десятью** кнопками; страницы (`Video`, `Audio`, `System`, `Camera`) — таблицы-листы
//! `55,78,417,366` в ОДНОЙ системе координат с диалогом: сдвига по странице не нужно. Две пары
//! кнопок НАЛОЖЕНЫ: `ok` и `back` — `118,378,209,416`, `cancel` и `exit` — `265,378,357,416`; какая
//! жива, решает режим: hit-test обходит ВИДИМЫЕ (`button_visible`).
//!
//! Выдумки порта (не доказаны в бинаре; каждая помечена `{ВЫВОД ПОРТА}` у определения, шестая
//! попадёт и сюда): (1) «пиксель → значение ползунка» (`OptionsScreenView::pixel_to_value`;
//! разведка прочла только «значение → пиксель», `0x4BDA1E`); (2) округление центрирования диалога
//! ([`OptionsScreenView::open`]; `sub_45CAF0` центрирует, округление нечётного остатка не
//! прочитано); (3) ВО ЧЁМ центрируется ([`OptionsScreenView::layout`]): в живом окне, тогда как
//! `sub_45CAF0` в листе-РОДИТЕЛЕ (решает положение в окне не 800×600); (4) момент переключения
//! флажка — на нажатии ([`OptionsScreenView::on_mouse_down`]; `sub_47F930` и соседи — обработчики
//! событий виджета, какой край мыши поднимает событие, не прочитано); (5) какая из 22 подсказок —
//! первая (`TIP_INDEX`; селектор `sub_480E70` не читали).
//!
//! Панель `SaveLoad` (`+104`, `sub_47D1A0`) — список слотов (`Scripts/interface/SaveLoad.txt`:
//! подложка `save.tga`, строка `slot`, маркер `selection`) — рисуется ОБОИМИ путями (CPU-хост
//! главного меню [`crate::shell::scenes::MenuScene`], подписи слотов должны читаться);
//! отсутствующая таблица не рисует ничего (ни заглушки, ни паники). `TipOfTheDay` режима 1 —
//! квадовым путём ([`OptionsScreenView::render_ui`]); CPU-путь ([`OptionsScreenView::render`])
//! оставляет пустым (нет текстовой машинерии).

use crate::core::config::SystemConfig;
use crate::data::vfs::Assets;
use crate::level::ui::{text_color, UiBlend, UiBuilder, UiResources};
use crate::logic::interface::Body;
use crate::logic::options::{self, Control, OptionsWrapper, Tab, SETTINGS};
use crate::logic::saves::{SaveSlot, SlotRow, SAVE_SLOTS};
use crate::shell::menu::{Screen, WidgetKind};
use crate::shell::scenes::{
    widget_mouse_sounds_with, widget_release_sound, WidgetSoundPlayer, WidgetSounds,
};
use skin_ui::raster::Canvas;
use skin_ui::scene::UiElementState;
use skin_ui::widget::{Hotspot, HotspotImages, HotspotSounds, HotspotState, Rect};
use winit::keyboard::KeyCode;

mod assets;
mod input;
mod render;
mod saveload;
#[cfg(test)]
mod tests;
mod types;
mod view;

use self::assets::*;
use self::input::*;
pub use self::saveload::*;
pub use self::types::*;
