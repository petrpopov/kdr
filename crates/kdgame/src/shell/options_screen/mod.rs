//! `OptionsScreen` — the settings dialog itself: four tabs, fifteen checkboxes, ten sliders and
//! the `ok`/`cancel` pair, drawn on the CPU raster.
//!
//! Recon: `docs/audit/recon-ingame-menu.md` (§3.1 the field map of `OptionsScreen`, §3.2 the three
//! modes read straight out of `sub_4807E0`, §3.4 the layout cross-checked against the shipped
//! tables, §5 what every button does), `docs/audit/recon-options-screen-apply.md` (§3 `ok`, §4
//! `cancel`), `docs/audit/recon-options-tabs-widgets.md` (§3 what the widgets store),
//! `docs/audit/recon-menu-graph.md` §1.3 (`OptionsScreen` is a CHILD dialog inside `OptionsMenu`,
//! not a form of its own — which is why `OptionsMenu.txt` is nothing but a backdrop).
//!
//! The arithmetic of the settings themselves is NOT here: it is [`crate::logic::options`], which
//! owns the 25-record `OptionsWrapper`, both conversion directions and the quantizer. This module
//! is the VIEW — geometry, art, hit testing — plus the three buttons' side effects.
//!
//! # The shape of the thing
//!
//! `Scripts/interface/OptionsScreen.txt` is one sheet `0,0,471,420` with a `frame.tga` backdrop and
//! **ten** buttons; the four tab pages are separate tables (`Video`, `Audio`, `System`, `Camera`),
//! each a sheet `55,78,417,366` with its own backdrop and its own controls. Both levels are
//! authored in the SAME coordinate system, so a control's authored rectangle plus the dialog's
//! offset is its screen rectangle — no per-page origin shift is needed.
//!
//! ⚠️ Two pairs of buttons are laid **on top of each other**: `ok` and `back` share
//! `118,378,209,416`, `cancel` and `exit` share `265,378,357,416`. Which pair is live is decided by
//! the mode, so hit testing must walk only the VISIBLE buttons — see [`button_visible`].
//!
//! # What the port invents, stated up front
//!
//! **Five** things below have no proof in the binary. Each is marked `[ВЫВОД ПОРТА]` at its own
//! definition, and this list is the whole of them — if a sixth appears, it belongs here too:
//!
//! 1. **the pixel → slider-value formula** ([`OptionsScreenView::pixel_to_value`]). The recon read
//!    the value → pixel direction out of `0x4BDA1E` and honestly left the inverse UNRESOLVED;
//! 2. **the rounding rule of the dialog's centring** ([`OptionsScreenView::open`]). `sub_45CAF0`
//!    centres the child, but the exact rounding of an odd remainder is not read;
//! 3. **what the dialog is centred IN** ([`OptionsScreenView::layout`]) — the live window, where
//!    `sub_45CAF0` centres a child in its PARENT sheet. A different invention from 2, and the one
//!    that decides where the dialog actually lands in a window that is not 800×600;
//! 4. **the moment a checkbox flips** — on mouse DOWN here ([`OptionsScreenView::on_mouse_down`];
//!    `sub_47F930` & co. are widget-event handlers, and which mouse edge raises that event is not
//!    read);
//! 5. **which of the 22 shipped hints the tip panel shows** ([`TIP_INDEX`]) — the first one,
//!    deterministically; the selector `sub_480E70` was never read.
//!
//! # What is deliberately NOT drawn
//!
//! Nothing any more: KDR-147 P9 волна 3 started drawing the `SaveLoad` panel (`+104`,
//! `sub_47D1A0`) — the save-slot list (the shipped `Scripts/interface/SaveLoad.txt` names its
//! backdrop `save.tga`, one `slot` row and a `selection` marker). A missing table still draws
//! nothing — no placeholder text, no panic.
//!
//! Mode 1's `TipOfTheDay` **is** drawn, by the quad path ([`OptionsScreenView::render_ui`]) — which
//! is the host mode 1 actually runs under. Only the CPU path ([`OptionsScreenView::render`]) leaves
//! it blank, having no text machinery. An earlier revision of this doc called the tip undrawn
//! outright, and stayed that way after the panel was implemented and tested. The `SaveLoad` panel
//! is the one panel BOTH paths draw: the main-menu slot list ([`crate::shell::scenes::MenuScene`])
//! is a CPU host and the slot captions have to be readable there.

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
