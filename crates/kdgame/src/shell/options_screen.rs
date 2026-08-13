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
//! Three things below have no proof in the binary and are marked `[ВЫВОД ПОРТА]` at their
//! definitions:
//!
//! - **the pixel → slider-value formula** ([`OptionsScreenView::pixel_to_value`]). The recon read
//!   the value → pixel direction out of `sub_4BDA1E` and honestly left the inverse UNRESOLVED;
//! - **the rounding rule of the dialog's centring** ([`OptionsScreenView::open`]). `sub_45CAF0`
//!   centres the child, but the exact rounding of an odd remainder is not read;
//! - **the moment a checkbox flips** — on mouse DOWN here (`sub_47F930` & co. are widget-event
//!   handlers, and which mouse edge raises that event is not read).
//!
//! # What is deliberately NOT drawn
//!
//! Modes 1 and 2 start on `TipOfTheDay` and `SaveLoad` respectively. Their visibility rules are
//! encoded and tested, but neither panel is drawn: the tip needs text and fonts (task B3) and the
//! save list needs save games, which do not exist. A missing panel draws nothing — no placeholder
//! text, no panic.

use crate::core::config::SystemConfig;
use crate::core::menu::{Screen, WidgetKind};
use crate::logic::interface::Body;
use crate::logic::options::{self, Control, OptionsWrapper, Tab, SETTINGS};
use crate::shell::assets::Assets;
use skin_ui::raster::Canvas;
use skin_ui::widget::{Hotspot, HotspotImages, HotspotSounds, HotspotState, Rect};

/// The logical canvas every menu screen is composed into (`sub_46BCE0` pins 800×600).
const SCREEN_WIDTH: i32 = 800;
const SCREEN_HEIGHT: i32 = 600;

/// `OptionsScreen+156`, the three-valued mode `sub_4807E0` writes (recon-ingame-menu §3.2).
///
/// The mode is baked into the INSTANCE — each `OptionsScreen` is born with its own button set —
/// rather than tested at click time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptionsMode {
    /// `0` — the settings screen of the main menu: `ok`/`cancel` and the tabs, starting on `Video`.
    Options,
    /// `1` — the in-game menu (key `M`): `back`/`exit`/`save`/`load` and the tabs, starting on
    /// `TipOfTheDay`.
    InGame,
    /// `2` — the "load or leave" screen: `ok`/`cancel` only, tabs hidden, starting on `SaveLoad`.
    LoadOnly,
}

/// `OptionsScreen+164`, the currently visible child panel: the four tabs of §3.1's field map plus
/// the two this port does not draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Video,
    Audio,
    System,
    Camera,
    /// `+100`, `sub_47D6D0`. Not drawn — see the module doc.
    Tip,
    /// `+104`, `sub_47D1A0`. Not drawn — see the module doc.
    SaveLoad,
}

impl Panel {
    /// The settings tab this panel is, or `None` for the two panels that carry no settings.
    #[must_use]
    fn tab(self) -> Option<Tab> {
        match self {
            Panel::Video => Some(Tab::Video),
            Panel::Audio => Some(Tab::Audio),
            Panel::System => Some(Tab::System),
            Panel::Camera => Some(Tab::Camera),
            Panel::Tip | Panel::SaveLoad => None,
        }
    }
}

/// What an input event asks the caller to do next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptionsOutcome {
    /// Nothing changed on screen.
    Idle,
    /// Something moved; repaint.
    Redraw,
    /// The dialog is finished — ≙ `controller->slot1()`, which for the main menu's instance is
    /// `sub_479E10`'s unconditional "back to `MainMenu`".
    Close,
}

/// The tab table each [`Tab`] is built from — the names `sub_47CCC0` pushes
/// (`off_6F2C6C..0x6F2C78`).
const TAB_TABLES: [(Tab, &str); 4] = [
    (Tab::Video, "Video"),
    (Tab::Audio, "Audio"),
    (Tab::System, "System"),
    (Tab::Camera, "Camera"),
];

/// The names of the ten buttons of `OptionsScreen.txt`, in table order.
const BUTTON_NAMES: [&str; 10] = [
    "video", "audio", "system", "camera", "ok", "cancel", "back", "exit", "save", "load",
];

/// `sub_4807E0`'s visibility table, verbatim (recon-ingame-menu §3.2).
///
/// | mode | `exit` `back` `save` `load` | `ok` `cancel` | tabs |
/// |---|---|---|---|
/// | 0 | hidden | **visible** | visible |
/// | 1 | **visible** | hidden | visible |
/// | 2 | hidden | **visible** | **hidden** |
#[must_use]
fn button_visible(mode: OptionsMode, name: &str) -> bool {
    match name {
        "ok" | "cancel" => matches!(mode, OptionsMode::Options | OptionsMode::LoadOnly),
        "back" | "exit" | "save" | "load" => mode == OptionsMode::InGame,
        "video" | "audio" | "system" | "camera" => mode != OptionsMode::LoadOnly,
        _ => false,
    }
}

/// One tab page: its own backdrop, positioned at its sheet's own corner.
struct PanelView {
    tab: Tab,
    background: Option<Canvas>,
    /// Screen coordinates of the page's top-left corner (its sheet corner plus the dialog offset).
    origin: (i32, i32),
}

/// The art a control draws with.
enum ControlArt {
    /// A `static` with `static_states = 2`: one picture per state, and state 0's slot is EMPTY in
    /// every one of the fifteen shipped rows — an unchecked box draws nothing at all and lets the
    /// page backdrop show through.
    Check { states: Vec<Option<Canvas>> },
    /// `progress.tga`, 131×15 — the WHOLE bar, not a knob. It is drawn clipped to
    /// `trunc(width * value)` columns (`0x4BDA1E mulss xmm0,[edi+0x40]; cvttss2si`).
    Slider { bar: Option<Canvas> },
}

/// One of the 25 settings widgets, resolved to a screen rectangle.
struct ControlView {
    /// Index into [`SETTINGS`] — and into `OptionsWrapper`'s record array.
    rec: usize,
    rect: Rect,
    art: ControlArt,
}

struct ButtonView {
    name: &'static str,
    hotspot: Hotspot<()>,
}

/// The settings dialog: state, art and hit testing. Self-contained — it never touches a window, and
/// every mutating entry point takes the settings registry as a plain `&mut` argument.
pub struct OptionsScreenView {
    mode: OptionsMode,
    /// Where the 471×420 sheet sits inside the 800×600 canvas.
    offset: (i32, i32),
    frame: Option<Canvas>,
    panels: Vec<PanelView>,
    buttons: Vec<ButtonView>,
    controls: Vec<ControlView>,
    /// ⭐ The DRAWN positions, in slider units, one per record. Filled from the registry on open
    /// and re-filled by `cancel`; the renderer reads this and never the config, so an edit that has
    /// not been applied yet is still visible on screen.
    values: [f32; 25],
    wrapper: OptionsWrapper,
    active: Panel,
    /// Index into [`Self::controls`] of the slider the mouse is dragging.
    dragging: Option<usize>,
}

impl OptionsScreenView {
    /// Read the five tables and their art, and stage every record's current position.
    ///
    /// Returns `None` when `OptionsScreen.txt` is not there or does not parse — the caller then
    /// simply shows no dialog, which is what a stock install without the data pack looks like.
    ///
    /// ⚠️ **[ВЫВОД ПОРТА]** the centring. `sub_45CAF0` centres the child dialog inside its parent;
    /// this port computes `(800 - 471) / 2` and `(600 - 420) / 2` with integer division, i.e. an odd
    /// remainder biases up/left. The original's rounding of that remainder was not read.
    #[must_use]
    pub fn open(assets: &Assets, mode: OptionsMode, config: &SystemConfig) -> Option<Self> {
        let screen = load_screen(assets, "OptionsScreen")?;
        let sheet_width = screen.region.x1 - screen.region.x0;
        let sheet_height = screen.region.y1 - screen.region.y0;
        let offset = (
            (SCREEN_WIDTH - sheet_width) / 2,
            (SCREEN_HEIGHT - sheet_height) / 2,
        );

        let frame = screen
            .background
            .as_deref()
            .and_then(|rel| load_tga(assets, rel));

        let mut buttons = Vec::new();
        for name in BUTTON_NAMES {
            let Some(widget) = screen.widget(name) else {
                continue;
            };
            let WidgetKind::Button { images, .. } = &widget.kind else {
                continue;
            };
            let rect = Rect::new(
                widget.region.x0 + offset.0,
                widget.region.y0 + offset.1,
                widget.region.x1 + offset.0,
                widget.region.y1 + offset.1,
            );
            buttons.push(ButtonView {
                name,
                hotspot: Hotspot::new(
                    rect,
                    HotspotImages {
                        normal: load_tga(assets, &images[0]),
                        selected: load_tga(assets, &images[1]),
                        pressed: load_tga(assets, &images[2]),
                        disabled: None,
                    },
                    // No menu button in this port has sound yet (a standing M1 debt shared with
                    // `shell::scenes::make_hotspot`), even though the table names one per button.
                    HotspotSounds::default(),
                    (),
                ),
            });
        }

        let mut panels = Vec::new();
        let mut controls = Vec::new();
        for (tab, table) in TAB_TABLES {
            let Some(page) = load_screen(assets, table) else {
                continue;
            };
            panels.push(PanelView {
                tab,
                background: page
                    .background
                    .as_deref()
                    .and_then(|rel| load_tga(assets, rel)),
                origin: (page.region.x0 + offset.0, page.region.y0 + offset.1),
            });
            for spec in SETTINGS.iter().filter(|spec| spec.tab == tab) {
                let Some(widget) = page.widget(spec.widget) else {
                    continue;
                };
                let art = match spec.control {
                    // The state pictures come off the ENGINE model, not off the projection: the
                    // projection filters empty paths out, and `static_image0` being empty is
                    // exactly the fact that makes an unchecked box draw nothing.
                    Control::Check => {
                        let images = match page.model.widget(spec.widget).map(|w| &w.body) {
                            Some(Body::Static(art)) => art.images.clone(),
                            _ => Vec::new(),
                        };
                        ControlArt::Check {
                            states: images
                                .iter()
                                .map(|rel| {
                                    if rel.is_empty() {
                                        None
                                    } else {
                                        load_tga(assets, rel)
                                    }
                                })
                                .collect(),
                        }
                    }
                    Control::Slider { .. } => {
                        let track = match &widget.kind {
                            WidgetKind::Slider { track, .. } => track.clone(),
                            _ => String::new(),
                        };
                        ControlArt::Slider {
                            bar: if track.is_empty() {
                                None
                            } else {
                                load_tga(assets, &track)
                            },
                        }
                    }
                };
                controls.push(ControlView {
                    rec: spec.rec,
                    rect: Rect::new(
                        widget.region.x0 + offset.0,
                        widget.region.y0 + offset.1,
                        widget.region.x1 + offset.0,
                        widget.region.y1 + offset.1,
                    ),
                    art,
                });
            }
        }

        let mut view = Self {
            mode,
            offset,
            frame,
            panels,
            buttons,
            controls,
            values: [0.0; 25],
            wrapper: OptionsWrapper::new(),
            active: match mode {
                OptionsMode::Options => Panel::Video,
                OptionsMode::InGame => Panel::Tip,
                OptionsMode::LoadOnly => Panel::SaveLoad,
            },
            dragging: None,
        };
        view.resync(config);
        Some(view)
    }

    /// The four tab constructors' resynchronization (`sub_47FFE0` Video, `sub_47FCD0` Audio,
    /// `sub_47FED0` System, `sub_47FDB0` Camera): re-read every drawn position out of the registry.
    /// Run once on open, and again after `cancel`.
    fn resync(&mut self, config: &SystemConfig) {
        for rec in 0..self.values.len() {
            self.values[rec] = options::from_config(rec, config);
        }
    }

    /// Paint the frame, the active page and every button the mode keeps visible.
    pub fn render(&self, canvas: &mut Canvas) {
        if let Some(frame) = &self.frame {
            canvas.blit_alpha(frame, self.offset.0, self.offset.1);
        }
        if let Some(tab) = self.active.tab() {
            if let Some(panel) = self.panels.iter().find(|panel| panel.tab == tab) {
                if let Some(background) = &panel.background {
                    canvas.blit_alpha(background, panel.origin.0, panel.origin.1);
                }
            }
            for control in self.controls.iter().filter(|c| SETTINGS[c.rec].tab == tab) {
                self.draw_control(canvas, control);
            }
        }
        for index in 0..self.buttons.len() {
            let button = &self.buttons[index];
            if !button_visible(self.mode, button.name) {
                continue;
            }
            if let Some(image) = pick(&button.hotspot.images, self.draw_state(index)) {
                canvas.blit_alpha(image, button.hotspot.rect.l, button.hotspot.rect.t);
            }
        }
    }

    fn draw_control(&self, canvas: &mut Canvas, control: &ControlView) {
        let value = self.values[control.rec];
        match &control.art {
            ControlArt::Check { states } => {
                // `sub_4BC060` stores a plain int state index; for `static_states = 2` the record's
                // float is only ever 0.0 or 1.0, so the index is the flag.
                let state = usize::from(value != 0.0);
                if let Some(Some(image)) = states.get(state) {
                    canvas.blit_alpha(image, control.rect.l, control.rect.t);
                }
            }
            ControlArt::Slider { bar: Some(bar) } => {
                let filled = (control.rect.w() as f32 * value) as i32;
                blit_clipped(canvas, bar, control.rect.l, control.rect.t, filled);
            }
            ControlArt::Slider { bar: None } => {}
        }
    }

    /// Which of the three button pictures a button draws with.
    ///
    /// ⭐ The active tab draws with the **pushed** picture. That is what the data forces: a tab's
    /// `button_image_normal` and `button_image_selected` name the SAME file (`*_n.tga`) and only
    /// `button_image_pushed` differs (`*_s.tga`), so "pushed" is the only art that can mark the
    /// open page.
    fn draw_state(&self, index: usize) -> HotspotState {
        let button = &self.buttons[index];
        let is_active_tab = matches!(
            (button.name, self.active),
            ("video", Panel::Video)
                | ("audio", Panel::Audio)
                | ("system", Panel::System)
                | ("camera", Panel::Camera)
        );
        if is_active_tab {
            HotspotState::Pressed
        } else {
            button.hotspot.state
        }
    }

    /// Move the mouse. A held slider keeps tracking; otherwise this only updates hover highlights.
    ///
    /// ⚠️ **Divergence, and it is a consequence of this method's signature carrying no registry.**
    /// An intermediate drag position moves the DRAWN knob only; the RECORD is staged on the press
    /// and again on the release. The original stages on every widget event, and for the five ⚡
    /// records also pokes the engine each time — so a player dragging the gamma slider there
    /// watches the screen brighten continuously. This port has no engine half at all, so the only
    /// thing lost here is the intermediate staging, which nothing can observe.
    pub fn on_mouse_move(&mut self, x: i32, y: i32) -> OptionsOutcome {
        if let Some(index) = self.dragging {
            let rec = self.controls[index].rec;
            self.values[rec] = self.pixel_to_value(index, x);
            return OptionsOutcome::Redraw;
        }
        let mut redraw = false;
        for index in 0..self.buttons.len() {
            if !button_visible(self.mode, self.buttons[index].name) {
                continue;
            }
            redraw |= self.buttons[index].hotspot.on_mouse(x, y, false).redraw;
        }
        if redraw {
            OptionsOutcome::Redraw
        } else {
            OptionsOutcome::Idle
        }
    }

    /// Press the mouse: a control under the cursor wins over a button (they never overlap in the
    /// shipped tables, and the controls belong to the page drawn on top of the frame).
    ///
    /// ⚠️ **[ВЫВОД ПОРТА]** a checkbox flips HERE, on the press. The recon read the handler
    /// (`sub_47F930` & co.: `setState(state == 0)` then push the new state into the wrapper) but not
    /// which mouse edge raises the widget event.
    pub fn on_mouse_down(&mut self, x: i32, y: i32, config: &mut SystemConfig) -> OptionsOutcome {
        if let Some(index) = self.hit_control(x, y) {
            let rec = self.controls[index].rec;
            match SETTINGS[rec].control {
                Control::Check => {
                    // `setState(*(widget+76) == 0)` -- a plain inversion of the current state.
                    let flipped = if self.values[rec] == 0.0 { 1.0 } else { 0.0 };
                    self.set_value(rec, flipped, &*config);
                }
                Control::Slider { .. } => {
                    self.dragging = Some(index);
                    let value = self.pixel_to_value(index, x);
                    self.set_value(rec, value, &*config);
                }
            }
            return OptionsOutcome::Redraw;
        }
        let mut redraw = false;
        for index in 0..self.buttons.len() {
            if !button_visible(self.mode, self.buttons[index].name) {
                continue;
            }
            redraw |= self.buttons[index].hotspot.on_mouse(x, y, true).redraw;
        }
        if redraw {
            OptionsOutcome::Redraw
        } else {
            OptionsOutcome::Idle
        }
    }

    /// Release the mouse: ends a drag, and fires at most one button.
    pub fn on_mouse_up(&mut self, x: i32, y: i32, config: &mut SystemConfig) -> OptionsOutcome {
        let dragged = self.dragging.take();
        if let Some(index) = dragged {
            // Commit the release position through the wrapper: the drag itself only moved the
            // drawn knob (see `on_mouse_move`).
            let rec = self.controls[index].rec;
            let value = self.pixel_to_value(index, x);
            self.set_value(rec, value, &*config);
        }
        let mut fired: Option<&'static str> = None;
        let mut redraw = dragged.is_some();
        for index in 0..self.buttons.len() {
            if !button_visible(self.mode, self.buttons[index].name) {
                continue;
            }
            // `Hotspot::on_release` raises `redraw` unconditionally, so a real change is measured
            // from the state itself -- otherwise every release anywhere on screen would repaint.
            let before = self.buttons[index].hotspot.state;
            let effects = self.buttons[index].hotspot.on_release(x, y);
            redraw |= self.buttons[index].hotspot.state != before;
            if effects.fire {
                fired = Some(self.buttons[index].name);
            }
        }
        match fired {
            Some(name) => self.activate(name, config),
            None if redraw => OptionsOutcome::Redraw,
            None => OptionsOutcome::Idle,
        }
    }

    /// `OptionsScreen::onWidget` (`sub_47EFE0`, slot 41), restricted to the buttons this port draws.
    fn activate(&mut self, name: &'static str, config: &mut SystemConfig) -> OptionsOutcome {
        match name {
            // `sub_4811A0` = Apply, ending in `sub_48F120(1)`: the WHOLE registry goes to the file,
            // every registered key, not only the touched ones. A write failure is reported and
            // swallowed -- a read-only profile directory must not kill the game.
            "ok" => {
                self.wrapper.apply(config);
                if let Err(error) = config.save() {
                    eprintln!("kdr: could not write system.cfg ({error})");
                }
                match self.mode {
                    OptionsMode::Options => OptionsOutcome::Close,
                    // §5.3: in mode 1 `ok` applies and drops back to the tip page; in mode 2 it
                    // applies and closes nothing at all.
                    OptionsMode::InGame => {
                        self.active = Panel::Tip;
                        OptionsOutcome::Redraw
                    }
                    OptionsMode::LoadOnly => OptionsOutcome::Redraw,
                }
            }
            // `sub_4800C0` = Revert, then the four tab resynchronizations. NO file write: the
            // reverted values sit in the registry and ride out on the next write.
            "cancel" => {
                self.wrapper.revert(config);
                match self.mode {
                    OptionsMode::Options => {
                        self.resync(config);
                        OptionsOutcome::Close
                    }
                    OptionsMode::InGame => {
                        self.resync(config);
                        self.active = Panel::Tip;
                        OptionsOutcome::Redraw
                    }
                    // §4: mode 2 closes WITHOUT resynchronizing -- there is no tab on screen to
                    // resynchronize.
                    OptionsMode::LoadOnly => OptionsOutcome::Close,
                }
            }
            "video" | "audio" | "system" | "camera" => {
                self.active = match name {
                    "video" => Panel::Video,
                    "audio" => Panel::Audio,
                    "system" => Panel::System,
                    _ => Panel::Camera,
                };
                OptionsOutcome::Redraw
            }
            // `back` (+120) is `controller->slot1()` outright (§5.1) -- the dialog is done.
            "back" => OptionsOutcome::Close,
            // `exit` (+116) needs a yes/no `QuestionBox` and then tears down the whole `GameScreen`
            // (§5.2); `save`/`load` need the `SaveLoad` panel. None of the three exists in this
            // port, and answering `Close` would silently turn them into `back`.
            _ => OptionsOutcome::Idle,
        }
    }

    /// Stage a record and mirror the value the WIDGET ends up holding into [`Self::values`] --
    /// `OptionsWrapper::set` quantizes, so the drawn position is the quantized one.
    ///
    /// ⛔ `config` is SHARED here on purpose: a widget setter reads the registry (for the ⚡
    /// records' backup) and never writes it. Only `ok`/`cancel` write. Keeping the reference
    /// shared makes that a compiler-checked fact on this side of the call too.
    fn set_value(&mut self, rec: usize, value: f32, config: &SystemConfig) {
        self.wrapper.set(rec, value, config);
        self.values[rec] = self.wrapper.value(rec);
    }

    /// ⚠️ **[ВЫВОД ПОРТА, не доказано]** pixel → slider value.
    ///
    /// The recon read the other direction out of the disassembler (`0x4BDA1E mulss xmm0,[edi+0x40];
    /// cvttss2si` — the knob's pixel offset is `trunc(width * value)`) and marked the INVERSE
    /// UNRESOLVED. This is the port's guess at it: a linear map of the rectangle onto `[0,1]`,
    /// clamped, then snapped by the record's own step (`sub_4BD980`, whose step is the hard-coded
    /// one in [`SETTINGS`] and NOT the dead `slide_step` column of the `.txt`).
    fn pixel_to_value(&self, index: usize, x: i32) -> f32 {
        let rect = self.controls[index].rect;
        let width = rect.w();
        if width <= 0 {
            return 0.0;
        }
        let raw = (x - rect.l) as f32 / width as f32;
        let clamped = raw.clamp(0.0, 1.0);
        options::quantize(clamped, SETTINGS[self.controls[index].rec].step())
    }

    /// The control under the cursor, searched only on the page that is actually visible.
    fn hit_control(&self, x: i32, y: i32) -> Option<usize> {
        let tab = self.active.tab()?;
        self.controls
            .iter()
            .position(|control| SETTINGS[control.rec].tab == tab && control.rect.contains(x, y))
    }
}

/// [`Hotspot::image`]'s picker, spelled out so [`OptionsScreenView::draw_state`] can override the
/// state for the active tab without mutating the hotspot.
fn pick(images: &HotspotImages, state: HotspotState) -> Option<&Canvas> {
    match state {
        HotspotState::Normal => images.normal.as_ref(),
        HotspotState::Hover => images.selected.as_ref().or(images.normal.as_ref()),
        HotspotState::Pressed => images
            .pressed
            .as_ref()
            .or(images.selected.as_ref())
            .or(images.normal.as_ref()),
        HotspotState::Disabled => images.disabled.as_ref().or(images.normal.as_ref()),
    }
}

/// Blit only the leftmost `width` columns of `src` — the progress bar's fill.
fn blit_clipped(canvas: &mut Canvas, src: &Canvas, x: i32, y: i32, width: i32) {
    if width <= 0 {
        return;
    }
    let width = (width as u32).min(src.w);
    for row in 0..src.h {
        let ty = y + row as i32;
        if ty < 0 || ty >= canvas.h as i32 {
            continue;
        }
        for column in 0..width {
            let tx = x + column as i32;
            if tx < 0 || tx >= canvas.w as i32 {
                continue;
            }
            let source = src.get(column, row);
            let blended = skin_ui::raster::over(source, canvas.get(tx as u32, ty as u32));
            canvas.px[(ty as u32 * canvas.w + tx as u32) as usize] = blended;
        }
    }
}

/// The tables are CP1251; reading them as UTF-8 fails outright on every screen carrying Cyrillic.
fn load_screen(assets: &Assets, name: &str) -> Option<Screen> {
    let bytes = std::fs::read(assets.screen_file(name)).ok()?;
    Screen::parse_bytes(&format!("{name}.txt"), &bytes).ok()
}

fn load_tga(assets: &Assets, rel: &str) -> Option<Canvas> {
    skin_ui::tga::decode(&std::fs::read(assets.asset(rel)).ok()?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::config::Setting;
    use std::path::PathBuf;

    const GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";

    /// The shipped-data harness the neighbouring `shell::scenes` tests use: skip cleanly when the
    /// proprietary tree is not mounted, but do NOT let a present-but-broken tree pass silently.
    fn open_mode(mode: OptionsMode, config: &SystemConfig) -> Option<OptionsScreenView> {
        let base = PathBuf::from(GAME_DIR);
        if !base.exists() {
            eprintln!("skip: {GAME_DIR} is not mounted");
            return None;
        }
        Some(
            OptionsScreenView::open(&Assets::new(base), mode, config)
                .expect("the shipped OptionsScreen.txt must build a dialog"),
        )
    }

    fn button(view: &OptionsScreenView, name: &str) -> Rect {
        view.buttons
            .iter()
            .find(|button| button.name == name)
            .unwrap_or_else(|| panic!("no `{name}` button"))
            .hotspot
            .rect
    }

    fn control(view: &OptionsScreenView, rec: usize) -> Rect {
        view.controls
            .iter()
            .find(|control| control.rec == rec)
            .unwrap_or_else(|| panic!("no control for record {rec}"))
            .rect
    }

    /// Press and release in the same spot — one whole click.
    fn click(
        view: &mut OptionsScreenView,
        x: i32,
        y: i32,
        config: &mut SystemConfig,
    ) -> OptionsOutcome {
        view.on_mouse_move(x, y);
        view.on_mouse_down(x, y, config);
        view.on_mouse_up(x, y, config)
    }

    fn centre(rect: Rect) -> (i32, i32) {
        ((rect.l + rect.r) / 2, (rect.t + rect.b) / 2)
    }

    // -- 1. The layout ---------------------------------------------------------------------------

    /// Ten buttons and exactly 25 controls, whose records are `0..25` with no gap and no repeat.
    #[test]
    fn the_shipped_tables_build_ten_buttons_and_all_twenty_five_controls() {
        let config = SystemConfig::default();
        let Some(view) = open_mode(OptionsMode::Options, &config) else {
            return;
        };
        let mut names: Vec<&str> = view.buttons.iter().map(|button| button.name).collect();
        names.sort_unstable();
        assert_eq!(
            names,
            [
                "audio", "back", "camera", "cancel", "exit", "load", "ok", "save", "system",
                "video",
            ]
        );
        assert_eq!(view.buttons.len(), 10);

        assert_eq!(view.controls.len(), 25);
        let mut recs: Vec<usize> = view.controls.iter().map(|control| control.rec).collect();
        recs.sort_unstable();
        assert_eq!(recs, (0..25).collect::<Vec<usize>>());

        // ⚠️ The two rows that are the easiest to swap: `System/path` is record 3 and
        // `System/hexgrid` is record 4, not the other way round.
        assert_eq!(SETTINGS[3].widget, "path");
        assert_eq!(SETTINGS[4].widget, "hexgrid");
        assert_ne!(control(&view, 3), control(&view, 4));
        // `path` sits BELOW `hexgrid` on the shipped page (139 vs 91), which is what pins the pair.
        assert_eq!(control(&view, 4).t, 91 + view.offset.1);
        assert_eq!(control(&view, 3).t, 139 + view.offset.1);
    }

    // -- 2. Geometry, in exact numbers ------------------------------------------------------------

    #[test]
    fn the_dialog_is_centred_and_its_ok_button_lands_where_the_table_plus_the_offset_says() {
        let config = SystemConfig::default();
        let Some(view) = open_mode(OptionsMode::Options, &config) else {
            return;
        };
        // (800 - 471) / 2 = 164, (600 - 420) / 2 = 90 -- computed, not hard-coded, in `open`.
        assert_eq!(view.offset, (164, 90));
        assert_eq!(button(&view, "ok"), Rect::new(282, 468, 373, 506));
        assert_eq!(button(&view, "ok").l, 118 + 164);
        assert_eq!(button(&view, "ok").r, 209 + 164);
        // The gamma slider, the one every numeric test below drags.
        assert_eq!(control(&view, 7), Rect::new(436, 421, 566, 435));
        assert_eq!(control(&view, 7).w(), 130);
    }

    // -- 3. Visibility per mode, both sides -------------------------------------------------------

    /// `ok` and `back` are the SAME rectangle; the mode decides which one the click reaches.
    #[test]
    fn the_shared_rectangle_belongs_to_ok_in_mode_zero_and_to_back_in_mode_one() {
        let config = SystemConfig::default();
        let Some(view) = open_mode(OptionsMode::Options, &config) else {
            return;
        };
        assert_eq!(button(&view, "ok"), button(&view, "back"));
        assert_eq!(button(&view, "cancel"), button(&view, "exit"));

        // Mode 0: the click is `ok` -- it applies and closes.
        let mut config = SystemConfig::default();
        let mut view = open_mode(OptionsMode::Options, &config).expect("mounted above");
        let (x, y) = centre(button(&view, "ok"));
        view.on_mouse_down(x, y, &mut config);
        view.set_value(0, 0.0, &config); // stage something so `ok` has work to do
        assert_eq!(
            view.on_mouse_up(x, y, &mut config),
            OptionsOutcome::Close,
            "in mode 0 the lower-left button is `ok`"
        );
        assert_eq!(config.get_str("game.marks_on_walls"), Some("0"));

        // Mode 1: the very same pixel is `back` -- it closes WITHOUT applying anything.
        let mut config = SystemConfig::default();
        let mut view = open_mode(OptionsMode::InGame, &config).expect("mounted above");
        view.active = Panel::Video; // the tabs are live in mode 1 too
        view.set_value(0, 0.0, &config);
        assert_eq!(click(&mut view, x, y, &mut config), OptionsOutcome::Close);
        assert_eq!(
            config.get_str("game.marks_on_walls"),
            None,
            "`back` is controller->slot1() alone -- it never runs Apply"
        );

        // And the save/load strips are dead in mode 0, live in mode 1.
        assert!(!button_visible(OptionsMode::Options, "save"));
        assert!(!button_visible(OptionsMode::Options, "load"));
        assert!(button_visible(OptionsMode::InGame, "save"));
        assert!(button_visible(OptionsMode::InGame, "load"));
        // Mode 2 hides the tabs and keeps ok/cancel.
        assert!(!button_visible(OptionsMode::LoadOnly, "video"));
        assert!(button_visible(OptionsMode::LoadOnly, "ok"));
        assert!(button_visible(OptionsMode::Options, "video"));
    }

    /// A click on `save`'s rectangle in mode 0 must reach nothing at all — it is hidden.
    #[test]
    fn a_hidden_button_is_not_clickable() {
        let mut config = SystemConfig::default();
        let Some(mut view) = open_mode(OptionsMode::Options, &config) else {
            return;
        };
        let (x, y) = centre(button(&view, "save"));
        assert_eq!(click(&mut view, x, y, &mut config), OptionsOutcome::Idle);
    }

    // -- 4. A checkbox ----------------------------------------------------------------------------

    #[test]
    fn clicking_a_checkbox_flips_the_drawn_state_but_reaches_the_registry_only_on_ok() {
        let mut config = SystemConfig::default();
        let Some(mut view) = open_mode(OptionsMode::Options, &config) else {
            return;
        };
        // `marks` (rec 0) starts ON: sub_4908A0 registers game.marks_on_walls as 1.
        assert_eq!(view.values[0], 1.0);
        let (x, y) = centre(control(&view, 0));
        assert_eq!(
            view.on_mouse_down(x, y, &mut config),
            OptionsOutcome::Redraw
        );
        assert_eq!(view.values[0], 0.0, "the drawn state flipped");
        assert!(view.wrapper.is_dirty(0));
        // ⛔ Record 0 is NOT one of the five immediate ones, so the config must not know yet.
        assert_eq!(config.get_str("game.marks_on_walls"), None);

        // Releasing must not flip it back.
        view.on_mouse_up(x, y, &mut config);
        assert_eq!(view.values[0], 0.0);
        assert_eq!(config.get_str("game.marks_on_walls"), None);

        // `ok` is what writes it.
        let (ok_x, ok_y) = centre(button(&view, "ok"));
        assert_eq!(
            click(&mut view, ok_x, ok_y, &mut config),
            OptionsOutcome::Close
        );
        assert_eq!(config.get_str("game.marks_on_walls"), Some("0"));
    }

    // -- 5. Dragging stages; only ok and cancel reach the registry ---------------------------------

    /// ⛔ **No setter writes the settings registry — not even one of the five ⚡ records.** Their
    /// callee lists (`logic::options`'s module doc) hold a registry READER plus an engine call and
    /// no `sub_48FC80`/`sub_48FFC0` at all: "immediate" is about the ENGINE (`sub_4ACDA0` and
    /// friends), which this port has no counterpart for. So a drag changes nothing outside the
    /// screen, and `ok` is what commits.
    ///
    /// The remaining asymmetry between the five and the other twenty is the BACKUP, and it is
    /// observable through `cancel`: gamma's setter takes one, `voices`' does not.
    #[test]
    fn a_drag_only_stages_and_only_the_immediate_records_take_a_backup() {
        let mut config = SystemConfig::default();
        let Some(mut view) = open_mode(OptionsMode::Options, &config) else {
            return;
        };
        // gamma, rec 7, one of the five ⚡ records.
        let rect = control(&view, 7);
        view.on_mouse_down(rect.r - 1, rect.t + 1, &mut config);
        view.on_mouse_up(rect.r - 1, rect.t + 1, &mut config);
        assert_eq!(view.values[7], 1.0, "the widget moved");
        assert_eq!(
            config.get_str("system.video.gamma"),
            None,
            "sub_480740 reads the registry for its backup and pokes sub_4ACDA0 -- it never writes"
        );
        assert_eq!(config.float("system.video.gamma"), 0.8, "still the default");

        // voices, rec 8, on the Audio page -- not one of the five.
        view.active = Panel::Audio;
        let rect = control(&view, 8);
        view.on_mouse_down(rect.r - 1, rect.t + 1, &mut config);
        view.on_mouse_up(rect.r - 1, rect.t + 1, &mut config);
        // 129/130 = 0.99230766, snapped by the volume step 0.01 down to 0.98999995 -- a volume
        // slider cannot reach 1.0 from its last pixel, unlike gamma's coarser 0.025 grid.
        assert_eq!(view.values[8], 0.98999995, "the widget moved");
        assert_ne!(view.values[8], 1.0);
        assert_eq!(config.get_str("game.sound.voicesvol"), None);

        // `ok` is the one thing that commits either of them.
        let (x, y) = centre(button(&view, "ok"));
        assert_eq!(click(&mut view, x, y, &mut config), OptionsOutcome::Close);
        assert_eq!(config.float("system.video.gamma"), 3.0);
        assert_eq!(config.int("game.sound.voicesvol"), 98);

        // ...and the other side, on a fresh screen: `cancel` after the same two drags writes gamma
        // BACK (its setter left a backup) and leaves `voices` untouched (it left none).
        let mut config = SystemConfig::default();
        let mut view = open_mode(OptionsMode::Options, &config).expect("mounted above");
        let rect = control(&view, 7);
        view.on_mouse_down(rect.r - 1, rect.t + 1, &mut config);
        view.on_mouse_up(rect.r - 1, rect.t + 1, &mut config);
        view.active = Panel::Audio;
        let rect = control(&view, 8);
        view.on_mouse_down(rect.r - 1, rect.t + 1, &mut config);
        view.on_mouse_up(rect.r - 1, rect.t + 1, &mut config);
        let (x, y) = centre(button(&view, "cancel"));
        assert_eq!(click(&mut view, x, y, &mut config), OptionsOutcome::Close);
        assert_eq!(
            config.get_str("system.video.gamma"),
            Some("0.8000001"),
            "Revert fed rec 7's backup through the applier, which DOES write"
        );
        assert_eq!(
            config.get_str("game.sound.voicesvol"),
            None,
            "rec 8 never set dirtyOld, so Revert had nothing to undo for it"
        );
    }

    // -- 6. Pixel -> value, in exact numbers ------------------------------------------------------

    /// ⚠️ The formula under test is the port's invention (see [`OptionsScreenView::pixel_to_value`]);
    /// these numbers pin what it computes, not what the original was measured to compute.
    #[test]
    fn the_pixel_to_value_map_hits_both_ends_and_quantizes_in_between() {
        let mut config = SystemConfig::default();
        let Some(mut view) = open_mode(OptionsMode::Options, &config) else {
            return;
        };
        let index = view
            .controls
            .iter()
            .position(|control| control.rec == 7)
            .expect("gamma");
        let rect = control(&view, 7);
        assert_eq!((rect.l, rect.r), (436, 566));

        // Left edge: 0/130 -> 0.0, and gamma's applier turns that into 0.0.
        assert_eq!(view.pixel_to_value(index, rect.l), 0.0);
        // Right edge (the last pixel INSIDE the rectangle): 129/130 = 0.99230766, which the 0.025
        // step rounds UP to exactly 1.0.
        assert_eq!(view.pixel_to_value(index, rect.r - 1), 1.0);
        assert_ne!(view.pixel_to_value(index, rect.r - 1), 0.99230766);
        // A pixel off the grid: 64/130 = 0.4923077 snaps to 0.5 -- the quantizer is doing work.
        assert_eq!(view.pixel_to_value(index, rect.l + 64), 0.5);
        assert_ne!(view.pixel_to_value(index, rect.l + 64), 0.4923077);
        assert_eq!(view.pixel_to_value(index, rect.l + 65), 0.5);
        // Outside the rectangle the clamp holds both ends.
        assert_eq!(view.pixel_to_value(index, rect.l - 50), 0.0);
        assert_eq!(view.pixel_to_value(index, rect.r + 50), 1.0);

        // ...and 0.5 on the gamma slider is what the applier would turn into 1.5 (`0x409FC0`:
        // p * 3.0). The applier does not RUN yet -- only `ok`/`cancel` run it -- so this asks the
        // conversion directly rather than looking in the registry.
        view.on_mouse_down(rect.l + 64, rect.t + 1, &mut config);
        assert_eq!(options::to_config(7, view.values[7]), Setting::Float(1.5));
        assert_eq!(config.get_str("system.video.gamma"), None);
        // The pixel one to the right of the rectangle is not a hit at all.
        assert!(view.hit_control(rect.r, rect.t + 1).is_none());
    }

    // -- 7. cancel --------------------------------------------------------------------------------

    /// `cancel` must do BOTH halves: `sub_4800C0` puts the registry back, and the four tab
    /// resynchronizations put the widgets back.
    #[test]
    fn cancel_restores_the_registry_and_the_drawn_slider_position() {
        let mut config = SystemConfig::default();
        let Some(mut view) = open_mode(OptionsMode::Options, &config) else {
            return;
        };
        // The screen was entered at the registered default, 0.8 -> position 0.26666668.
        assert_eq!(config.float("system.video.gamma"), 0.8);
        assert_eq!(view.values[7], 0.26666668);

        let rect = control(&view, 7);
        view.on_mouse_down(rect.r - 1, rect.t + 1, &mut config);
        view.on_mouse_up(rect.r - 1, rect.t + 1, &mut config);
        assert_eq!(view.values[7], 1.0);
        assert_eq!(
            config.get_str("system.video.gamma"),
            None,
            "the drag staged the value and nothing more"
        );

        let (x, y) = centre(button(&view, "cancel"));
        assert_eq!(click(&mut view, x, y, &mut config), OptionsOutcome::Close);
        // ⛔ 0.8 * 0.33333334f is stored as the backup and 0.26666668 * 3.0f comes back as
        // 0.8000001, not 0.8 -- gamma's own (mild) version of the shipped volume bug. Pinned
        // exactly; an "almost 0.8" assert would hide it.
        assert_eq!(config.float("system.video.gamma"), 0.8000001);
        assert_ne!(config.float("system.video.gamma"), 3.0);
        // ...and the SECOND half: the drawn position followed the registry back down. It lands one
        // f32 step ABOVE where it started (0.2666667 vs 0.26666668), because the resynchronization
        // reads the drifted 0.8000001 back out -- the same round trip, seen from the widget side.
        assert_eq!(view.values[7], 0.2666667);
        assert_ne!(view.values[7], 0.26666668);
        assert_ne!(
            view.values[7], 1.0,
            "the widget did not stay where it was dragged"
        );
    }

    // -- 8. Tabs ----------------------------------------------------------------------------------

    #[test]
    fn clicking_a_tab_switches_the_page_and_moves_the_pushed_artwork_with_it() {
        let mut config = SystemConfig::default();
        let Some(mut view) = open_mode(OptionsMode::Options, &config) else {
            return;
        };
        let index_of = |view: &OptionsScreenView, name: &str| {
            view.buttons
                .iter()
                .position(|button| button.name == name)
                .expect("tab button")
        };
        let (video, audio) = (index_of(&view, "video"), index_of(&view, "audio"));

        assert_eq!(view.active, Panel::Video);
        assert_eq!(view.draw_state(video), HotspotState::Pressed);
        assert_ne!(view.draw_state(audio), HotspotState::Pressed);

        let (x, y) = centre(button(&view, "audio"));
        assert_eq!(click(&mut view, x, y, &mut config), OptionsOutcome::Redraw);
        assert_eq!(view.active, Panel::Audio);
        assert_eq!(view.draw_state(audio), HotspotState::Pressed);
        assert_ne!(
            view.draw_state(video),
            HotspotState::Pressed,
            "the old tab gave the pushed picture back"
        );
        // ...and the Video page's controls are no longer reachable by the mouse.
        let marks = centre(control(&view, 0));
        assert!(view.hit_control(marks.0, marks.1).is_none());
        // The Audio page's are.
        let voices = centre(control(&view, 8));
        assert!(view.hit_control(voices.0, voices.1).is_some());
    }

    // -- 9. The renderer actually puts pixels down ------------------------------------------------

    #[test]
    fn render_paints_the_frame_inside_the_dialog_and_nothing_outside_it() {
        let config = SystemConfig::default();
        let Some(view) = open_mode(OptionsMode::Options, &config) else {
            return;
        };
        let mut canvas = Canvas::new(SCREEN_WIDTH as u32, SCREEN_HEIGHT as u32);
        view.render(&mut canvas);

        // (164 + 471/2, 90 + 420/2) = (399, 300) -- the middle of the frame.
        let inside = canvas.get(399, 300);
        let outside = canvas.get(10, 10);
        assert_eq!(outside, 0, "the canvas outside the dialog is untouched");
        assert_ne!(inside, outside, "the frame must have been drawn");
        assert_eq!(inside >> 24, 0xFF, "frame.tga is 24-bit, i.e. opaque");

        // The pixel just outside the frame's right edge is still untouched, the one just inside is
        // not -- both sides of the dialog's own boundary.
        assert_eq!(canvas.get((164 + 471) as u32, 300), 0);
        assert_ne!(canvas.get((164 + 470) as u32, 300), 0);
    }

    // -- The three modes' starting panels ---------------------------------------------------------

    /// Modes 1 and 2 are expressible even though their panels are not drawn: the start panel and
    /// the button set are both what `sub_4807E0` says.
    #[test]
    fn every_mode_starts_on_the_panel_sub_4807e0_selects() {
        let config = SystemConfig::default();
        let Some(view) = open_mode(OptionsMode::Options, &config) else {
            return;
        };
        assert_eq!(view.active, Panel::Video);
        assert_eq!(
            open_mode(OptionsMode::InGame, &config).unwrap().active,
            Panel::Tip
        );
        assert_eq!(
            open_mode(OptionsMode::LoadOnly, &config).unwrap().active,
            Panel::SaveLoad
        );
        // A panel that carries no settings has no tab, so nothing is hit-tested on it and nothing
        // is drawn -- the documented "missing panel draws nothing" rule.
        assert_eq!(Panel::Tip.tab(), None);
        assert_eq!(Panel::SaveLoad.tab(), None);
        assert_eq!(Panel::Video.tab(), Some(Tab::Video));
    }

    /// A view over a directory with no game data at all answers `None` instead of panicking.
    #[test]
    fn a_missing_data_tree_yields_no_dialog() {
        let assets = Assets::new(PathBuf::from("/nonexistent-kdr-root"));
        assert!(
            OptionsScreenView::open(&assets, OptionsMode::Options, &SystemConfig::default())
                .is_none()
        );
    }
}
