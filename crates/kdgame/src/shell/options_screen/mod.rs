//! `OptionsScreen` — сам диалог настроек: четыре вкладки, пятнадцать флажков, десять ползунков и пара `ok`/`cancel`, рисуемые на CPU-растре.
//!
//! Арифметика самих настроек ЗДЕСЬ НЕ живёт: она в [`crate::logic::options`], который владеет 25-записным `OptionsWrapper`, обоими направлениями преобразования и квантователем. Этот модуль — ВИД: геометрия, арт, hit-test — плюс побочные эффекты трёх кнопок. `OptionsScreen` — ДОЧЕРНИЙ диалог внутри `OptionsMenu`, а не форма сама по себе, поэтому `OptionsMenu.txt` — не более чем подложка. Три режима прочитаны прямо из `sub_4807E0`.
//! Устройство: `Scripts/interface/OptionsScreen.txt` — один лист `0,0,471,420` с подложкой `frame.tga` и **десятью** кнопками; четыре страницы вкладок — отдельные таблицы (`Video`, `Audio`, `System`, `Camera`), каждая — лист `55,78,417,366` со своей подложкой и своими контролами. Оба уровня написаны в ОДНОЙ системе координат, так что написанный прямоугольник контрола плюс сдвиг диалога — его экранный прямоугольник: сдвига по странице не нужно. Две пары кнопок лежат НАЛОЖЕННЫМИ друг на друга: `ok` и `back` делят `118,378,209,416`, `cancel` и `exit` — `265,378,357,416`. Какая пара жива, решает режим, поэтому hit-test обходит только ВИДИМЫЕ кнопки — см. [`button_visible`].
//! Что порт придумывает, заявлено заранее: **пять** мест ниже не имеют доказательства в бинаре; каждое помечено `[ВЫВОД ПОРТА]` у своего определения, и этот список — все они (появится шестое — оно тоже сюда).
//! (1) формула «пиксель → значение ползунка» ([`OptionsScreenView::pixel_to_value`]): разведка прочла направление «значение → пиксель» из `0x4BDA1E` и честно оставила обратное нерешённым;
//! (2) правило округления центрирования диалога ([`OptionsScreenView::open`]): `sub_45CAF0` центрирует ребёнка, но точное округление нечётного остатка не прочитано;
//! (3) ВО ЧЁМ центрируется диалог ([`OptionsScreenView::layout`]): в живом окне, тогда как `sub_45CAF0` центрирует ребёнка в листе-РОДИТЕЛЕ. Другая выдумка, нежели 2, и она решает, где диалог окажется в окне не 800×600;
//! (4) момент переключения флажка — здесь на нажатии мыши ([`OptionsScreenView::on_mouse_down`]; `sub_47F930` и соседи — обработчики событий виджета, а какой край мыши поднимает событие, не прочитано);
//! (5) какую из 22 поставочных подсказок показывает панель — первую, детерминированно ([`TIP_INDEX`]); селектор `sub_480E70` не читали.
//! Не нарисовано намеренно больше ничего: панель `SaveLoad` (`+104`, `sub_47D1A0`) — список слотов сохранения (поставочный `Scripts/interface/SaveLoad.txt` называет подложку `save.tga`, одну строку `slot` и маркер `selection`) — рисуется; отсутствующая таблица по-прежнему ничего не рисует — ни текста-заглушки, ни паники. `TipOfTheDay` режима 1 рисуется квадовым путём ([`OptionsScreenView::render_ui`]) — хостом, под которым режим 1 реально идёт; CPU-путь ([`OptionsScreenView::render`]) оставляет его пустым, не имея текстовой машинерии. Панель `SaveLoad` — единственная, которую рисуют ОБА пути: список слотов главного меню ([`crate::shell::scenes::MenuScene`]) — CPU-хост, и подписи слотов там должны читаться.

use crate::core::config::SystemConfig;
use crate::core::menu::{Screen, WidgetKind};
use crate::level::ui::{text_color, UiBlend, UiBuilder, UiResources};
use crate::logic::interface::Body;
use crate::logic::options::{self, Control, OptionsWrapper, Tab, SETTINGS};
use crate::logic::saves::{SaveSlot, SlotRow, SAVE_SLOTS};
use crate::shell::assets::Assets;
use crate::shell::scenes::{
    widget_mouse_sounds, widget_release_sound, WidgetSoundPlayer, WidgetSounds,
};
use skin_ui::raster::Canvas;
use skin_ui::widget::{Hotspot, HotspotImages, HotspotSounds, HotspotState, Rect};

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
