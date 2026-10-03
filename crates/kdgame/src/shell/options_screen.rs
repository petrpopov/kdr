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
    /// `+100`, `sub_47D6D0`. Drawn by [`OptionsScreenView::render_ui`] alone: it is the only one of
    /// the two hosts that has a text machinery, so the CPU [`OptionsScreenView::render`] path
    /// leaves it blank.
    Tip,
    /// `+104`, `sub_47D1A0` — the save-slot list. DRAWN, on both paths —
    /// the main-menu slot list is a CPU host and the captions have to be readable there. See
    /// [`SaveLoadPanel`].
    SaveLoad,
}

/// `SaveLoad::setStrategy` (`sub_4809B0`): к какому краю панель готовит выбранный слот —
/// ЗАПИСЬ (кнопка `save`, код 1) или ЗАГРУЗКА (кнопка `load`, код 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveLoadStrategy {
    /// `setStrategy(1)`: `ok` запишет сейв в выбранный слот.
    Save,
    /// `setStrategy(2)`: `ok` загрузит выбранный слот.
    Load,
}

/// Шаг строк списка. Снят с оригинала (хвосты KDR-147, `sub_47D1A0`):
/// панель строит **восемь** пар виджетов, и между строками зовёт `sub_4773C0` — сдвиг
/// региона на `dy = (низ − верх) + 5`, т.е. «высота строки 27px (лист `slot`
/// 66,87,396,114) + 5px зазор» = **32px**.
const SAVE_LOAD_ROW_GAP: i32 = 5;

/// Цвет строки-отказа и подписи НЕчитаемого занятого слота. Снят с оригинала (хвосты
/// `sub_47DEA0`): у нечитаемого сейва имя уровня в строке рисуется цветом
/// `13039326` = `0xC6F6DE` (бледно-розовый), читаемый — своим цветом по умолчанию.
/// Отказ «слот не выбран» у оригинала молчит (`sub_47FA60` при отказе `sub_47E850`
/// просто ничего не делает); порт оставляет сообщение на панели **[ВЫВ ПОРТА]**, но
/// красит его оригинальным цветом.
const SAVE_LOAD_ERROR_COLOR: u32 = 0xC6F6_DE;

/// Состояние панели `SaveLoad` (`+104`, `sub_47D1A0`) — стратегия,
/// строки слотов, выбор и отказ последней операции. Строки хост кладёт готовыми
/// ([`OptionsScreenView::refresh_save_slots`]); выбор и клики по строкам — здесь.
///
/// Отказ последней операции загрузки/выбора, показанный на панели. Свой текст — потому что
/// тексты отказов оригинала (`sub_47E850` пустое имя → молчаливый отказ, экран `off_6F28A4`
/// = возврат в `GameMenu`) порт не воспроизводит дословно; порт пишет текст ошибки как есть.
struct SaveLoadPanel {
    /// Запись или загрузка — чьё `ok` сейчас на панели.
    strategy: SaveLoadStrategy,
    /// Строки слотов, перечитанные хостом при открытии панели и после записи.
    rows: Vec<SlotRow>,
    /// Выбранная строка; `None` — пока не выбрана (`ok` тогда отказывает, ≙ `sub_47E850`
    /// «пустое имя → отказ»).
    selected: Option<SaveSlot>,
    /// Отказ последней операции (нечитаемый файл, слот не выбран). Снимается выбором строки.
    error: Option<String>,
    /// Прямоугольники строк в координатах ДИАЛОГА (лист `OptionsScreen.txt` 471×420) —
    /// те же координаты, в которых живут кнопки и вкладки.
    row_rects: Vec<Rect>,
}

impl SaveLoadPanel {
    fn new(strategy: SaveLoadStrategy, row_rects: Vec<Rect>) -> Self {
        Self {
            strategy,
            rows: Vec::new(),
            selected: None,
            error: None,
            row_rects,
        }
    }

    /// Строка под точкой, если она попадает в список.
    fn hit_row(&self, x: i32, y: i32) -> Option<usize> {
        self.row_rects
            .iter()
            .position(|rect| rect.contains(x, y))
            .filter(|index| *index < self.rows.len())
    }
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
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OptionsOutcome {
    /// Nothing changed on screen.
    Idle,
    /// Something moved; repaint.
    Redraw,
    /// The dialog is finished — ≙ `controller->slot1()`, which for the main menu's instance is
    /// `sub_479E10`'s unconditional "back to `MainMenu`".
    Close,
    /// `exit` was pressed (mode 1 only): the host must ask `mm_exitfromgame` and, on a yes, tear the
    /// level down. ≙ `sub_47EFE0`'s `+116` branch calling `sub_47A9C0` before it writes
    /// `OptionsScreen+160 = 1` — the question is a separate object here because it cannot block
    /// (see [`crate::shell::question_box`]).
    ConfirmExit,
    /// `ok` в режиме 2 — «загрузить выбранный сейв» (`recon-ingame-menu` §4: панель
    /// `SaveLoad`, `ok` грузит). МАШИНИСТ (хозяин диалога) решает, что значит «грузить»: в
    /// оригинале это механизм сейвов, у порта его нет, поэтому хост уводит в главное меню —
    /// то же «снос уровня», что у `Esc`. Настройки при этом НЕ применяются и файл конфигурации
    /// не пишется: на панели режима 2 настроек нет вовсе.
    ///
    /// ⛔ Вышел из употребления в `ok` панели `SaveLoad` теперь несёт ВЫБРАННЫЙ СЛОТ
    /// ([`OptionsOutcome::LoadSlot`]), а не голый факт «грузи».
    #[allow(dead_code)]
    Load,
    /// Кнопка `save`/`load` (≙ `SaveLoad::setStrategy(1)`/`(2)`,
    /// `sub_4809B0`) открыла панель `SaveLoad`. Хост обязан перечитать строки слотов
    /// ([`OptionsScreenView::refresh_save_slots`]) — файлы могли измениться с прошлого раза,
    /// — иначе это тот же [`OptionsOutcome::Redraw`].
    SaveLoadOpened,
    /// `ok` на панели `SaveLoad` в стратегии ЗАПИСИ — записать сейв в
    /// выбранный слот. Занятый слот хост сначала спрашивает (`mm_resaving`, `sub_47DC30` →
    /// `sub_47A9C0`), отказ по гейту «мир осел» — его дело.
    SaveSlot(SaveSlot),
    /// `ok` на панели `SaveLoad` в стратегии ЗАГРУЗКИ — загрузить
    /// выбранный слот (снос уровня и пересборка — дело хоста, ⟙ `OptionsScreen+160 = 2`).
    /// Файл хост читает сам: отказ (`Wrong save version`-класс) остаётся сообщением на панели.
    LoadSlot(SaveSlot),
}

/// The string resource `sub_47EFE0` pushes into the confirmation before leaving a level:
/// «Завершить игру и выйти в главное меню?» (`Scripts/Logic/str_res.txt`, section `MenuMgr.cpp`).
pub const EXIT_QUESTION_KEY: &str = "mm_exitfromgame";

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

/// Which of the ten buttons is on screen right now.
///
/// `sub_4807E0` (`OptionsScreen::setMode`) sets the state a dialog OPENS in, and that much this
/// port reads straight off the disassembler (recon-ingame-menu §3.2):
///
/// | mode | `exit` `back` `save` `load` | `ok` `cancel` | tabs | opening panel |
/// |---|---|---|---|---|
/// | 0 | hidden | **visible** | visible | `Video` |
/// | 1 | **visible** | hidden | visible | `TipOfTheDay` |
/// | 2 | hidden | **visible** | **hidden** | `SaveLoad` |
///
/// ⛔ **But `setMode` is not the whole story, and taking it for the whole story was a real defect.**
/// Measured on the running original (owner's screenshots, 2026-08-15): the in-game dialog opens on
/// the tip page with `НАЗАД`/`ВЫХОД` exactly as the table says — and the moment any of the four tabs
/// is clicked, the same two rectangles become `ОК`/`ОТМЕНА`. `ok` there applies and drops back to
/// the tip page, which is precisely the mode-1 behaviour `recon-ingame-menu` §5.3 already described
/// for a button its own §3.2 called unreachable. So the pair is chosen by the PANEL, not by the
/// mode.
///
/// This port therefore keys the pair off `panel`. ⚠️ The mechanism in the binary is **not yet
/// found**: `sub_47EFE0`'s four tab arms only hide the old panel and show the new one (slot 68 on
/// `+84..+96`), and touch no button. Whatever re-shows `ok`/`cancel` is somewhere else, and until
/// someone finds it this function is written from the MEASUREMENT rather than from the code.
///
/// The defect this cost: a settings change made in the in-game menu could never be applied at all
/// — the only reachable bottom-left button was `back`, and `back` is `controller->slot1()` alone.
/// Hidden-movement checkboxes are the one group of settings that is only ever interesting mid-level,
/// so they were the ones nobody could change.
#[must_use]
fn button_visible(mode: OptionsMode, panel: Panel, name: &str) -> bool {
    match name {
        // ⛔ In mode 1 this pair depends on the PANEL, not on the mode alone -- see this function's
        // own doc. On the tip page it is `back`/`exit` that occupy the two rectangles; the moment a
        // settings tab is up, `ok`/`cancel` do. и на панели `SaveLoad` —
        // ей нужен свой «подтвердить/отменить» [ВЫВ ПОРТА: как режим 2 «загрузись или уходи»,
        // чья панель это та же `SaveLoad` с `ok`/`cancel`].
        "ok" | "cancel" => match mode {
            OptionsMode::Options | OptionsMode::LoadOnly => true,
            OptionsMode::InGame => panel.tab().is_some() || panel == Panel::SaveLoad,
        },
        "back" | "exit" => {
            mode == OptionsMode::InGame && panel.tab().is_none() && panel != Panel::SaveLoad
        }
        "save" | "load" => mode == OptionsMode::InGame,
        "video" | "audio" | "system" | "camera" => mode != OptionsMode::LoadOnly,
        _ => false,
    }
}

/// One tab page: its own backdrop, positioned at its sheet's own corner.
struct PanelView {
    tab: Tab,
    background: Option<Canvas>,
    /// The backdrop's logical path, for the GPU path — see [`OptionsScreenView::render_ui`].
    background_logical: String,
    /// Screen coordinates of the page's top-left corner (its sheet corner plus the dialog offset).
    origin: (i32, i32),
}

/// The art a control draws with.
enum ControlArt {
    /// A `static` with `static_states = 2`: one picture per state, and state 0's slot is EMPTY in
    /// every one of the fifteen shipped rows — an unchecked box draws nothing at all and lets the
    /// page backdrop show through.
    Check { states: Vec<Option<Canvas>> },
    /// `progress.tga`, 131×15, drawn clipped to its leftmost `trunc(width * value)` columns.
    ///
    /// Two claims, and only one of them is read off the binary:
    ///
    /// - **[ДИЗ]** the number of columns is a TRUNCATION, not a rounding: `0x4BDA1E mulss
    ///   xmm0,[edi+0x40]; cvttss2si`. Pinned in exact pixels by
    ///   [`the_slider_fill_truncates_the_column_count_it_never_rounds_it`][test], on both drawing
    ///   paths;
    /// - **[ВЫВ, трактовка порта]** that this number is a FILL WIDTH — i.e. that the picture is the
    ///   whole bar and gets clipped — rather than the position of a knob drawn at it. The recon
    ///   names the value `knob_px`, «позиция бегунка» (`recon-options-tabs-widgets.md`, lines 166
    ///   and 494), and
    ///   never read what the widget does with it. The DATA leans this way (the picture is 131 px
    ///   wide against a 130 px region, so as a knob it would be the size of its own track), which is
    ///   why the port draws it this way — but "the whole bar, not a knob" is this port's reading of
    ///   the art, not something anyone disassembled.
    ///
    /// [test]: tests::the_slider_fill_truncates_the_column_count_it_never_rounds_it
    Slider { bar: Option<Canvas> },
}

/// One of the 25 settings widgets, resolved to a screen rectangle.
struct ControlView {
    /// Index into [`SETTINGS`] — and into `OptionsWrapper`'s record array.
    rec: usize,
    rect: Rect,
    art: ControlArt,
    /// The same art by logical path, one entry per state for a checkbox and exactly one for a
    /// slider. An empty string means "this state draws nothing", which is the shipped state 0.
    logicals: Vec<String>,
}

struct ButtonView {
    name: &'static str,
    hotspot: Hotspot<()>,
    /// The three pictures by logical path, in COLUMN order (normal, selected, pushed).
    logicals: [String; 3],
    /// W2: слоты звука этой кнопки ≙ `WidgetSoundMgr` у кнопки-виджета (лист несёт только
    /// `button_sound_pushed` — hover/release у шипнутых опций молчат, и это данные).
    sounds: WidgetSounds,
}

/// The settings dialog: state, art and hit testing. Self-contained — it never touches a window, and
/// every mutating entry point takes the settings registry as a plain `&mut` argument.
pub struct OptionsScreenView {
    mode: OptionsMode,
    /// Where the sheet's top-left corner sits in the canvas, ≙ `sub_45CAF0`'s centring.
    offset: (i32, i32),
    /// The sheet's own size (`471×420`), kept so [`Self::layout`] can re-centre it.
    sheet: (i32, i32),
    frame: Option<Canvas>,
    /// The frame's logical path — see [`Self::render_ui`].
    frame_logical: String,
    /// `TipOfTheDay.txt` with its single `tip` widget already carrying the chosen hint. `None` when
    /// either the sheet or `Tips.txt` is missing; a missing panel draws nothing, and no placeholder.
    tip: Option<crate::logic::interface::Screen>,
    panels: Vec<PanelView>,
    buttons: Vec<ButtonView>,
    controls: Vec<ControlView>,
    /// The DRAWN positions, in slider units, one per record. Filled from the registry on open
    /// and re-filled by `cancel`; the renderer reads this and never the config, so an edit that has
    /// not been applied yet is still visible on screen.
    values: [f32; 25],
    wrapper: OptionsWrapper,
    active: Panel,
    /// Index into [`Self::controls`] of the slider the mouse is dragging.
    dragging: Option<usize>,
    /// Панель сейвов — стратегия, строки, выбор, отказ.
    save_load: SaveLoadPanel,
    /// Угол листа `SaveLoad.txt` (53,77,415,365) на экране — подложка рисуется из него.
    save_load_origin: (i32, i32),
    /// Подложка панели `SaveLoad.txt` (`save.tga`) — логический путь (обе дороги рисования
    /// идут через [`UiBuilder`], канвасы не нужны).
    save_load_backdrop_logical: String,
    /// Маркер выбора (`selection.tga`) — логический путь.
    save_load_selection_logical: String,
    /// Ресурсы для CPU-хоста (MenuScene): тот же [`UiBuilder`] кадр панели блютится в холст.
    save_load_resources: UiResources,
    /// Гарнитура и цвет подписей строк — `edit_font`/`edit_color` из `SaveLoad.txt`.
    save_load_face: String,
    save_load_color: [f32; 4],
    /// W2 ≙ `WidgetSoundMgr::Player`: звуки кнопок этого диалога (лист называет по одному
    /// блоку на кнопку — `options_button_ok` и т.п.).
    widget_sounds: WidgetSoundPlayer,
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

        let frame_logical = screen.background.clone().unwrap_or_default();
        let frame = screen
            .background
            .as_deref()
            .and_then(|rel| load_tga(assets, rel));

        let mut buttons = Vec::new();
        for name in BUTTON_NAMES {
            let Some(widget) = screen.widget(name) else {
                continue;
            };
            let WidgetKind::Button { images, sounds } = &widget.kind else {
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
                    // skin_ui's wav-path contract stays unused here: the menu's widget sounds
                    // are .seng BLOCK NAMES played through muffle (W2, `WidgetSoundPlayer`),
                    // which is what the table actually names.
                    HotspotSounds::default(),
                    (),
                ),
                logicals: images.clone(),
                sounds: WidgetSounds::from_columns(sounds),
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
                background_logical: page.background.clone().unwrap_or_default(),
                origin: (page.region.x0 + offset.0, page.region.y0 + offset.1),
            });
            for spec in SETTINGS.iter().filter(|spec| spec.tab == tab) {
                let Some(widget) = page.widget(spec.widget) else {
                    continue;
                };
                let (art, logicals) = match spec.control {
                    // The state pictures come off the ENGINE model, not off the projection: the
                    // projection filters empty paths out, and `static_image0` being empty is
                    // exactly the fact that makes an unchecked box draw nothing.
                    Control::Check => {
                        let images = match page.model.widget(spec.widget).map(|w| &w.body) {
                            Some(Body::Static(art)) => art.images.clone(),
                            _ => Vec::new(),
                        };
                        (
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
                            },
                            images,
                        )
                    }
                    Control::Slider { .. } => {
                        let track = match &widget.kind {
                            WidgetKind::Slider { track, .. } => track.clone(),
                            _ => String::new(),
                        };
                        (
                            ControlArt::Slider {
                                bar: if track.is_empty() {
                                    None
                                } else {
                                    load_tga(assets, &track)
                                },
                            },
                            vec![track],
                        )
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
                    logicals,
                });
            }
        }

        // Панель сейвов (`Scripts/interface/SaveLoad.txt`). Таблица
        // объявляет подложку `save.tga` (лист 53,77,415,365 — в той же системе координат, что
        // вкладки: их виджеты лежат в координатах диалога без сдвига на угол листа, см.
        // [`ControlView`]), ОДНУ строку-шаблон `slot` и `selection`-маркер того же размера.
        // Список рисуется кодом оригинала (`sub_47D1A0`: восемь строк, шаг «высота + 5px»
        // через [`SAVE_LOAD_ROW_GAP`] — снято хвостами KDR-147); все строки влезают в
        // панель, прокрутки в оригинале нет.
        let save_load_table = load_screen(assets, "SaveLoad");
        let save_load_origin = save_load_table
            .as_ref()
            .map(|table| (table.region.x0 + offset.0, table.region.y0 + offset.1))
            .unwrap_or((offset.0, offset.1));
        let slot_region = save_load_table.as_ref().and_then(|table| {
            table.widget("slot").map(|widget| {
                (
                    widget.region.x0,
                    widget.region.y0,
                    widget.region.x1,
                    widget.region.y1,
                )
            })
        });
        let row_rects = match slot_region {
            Some((l, t, r, b)) => SAVE_SLOTS
                .iter()
                .enumerate()
                .map(|(index, _)| {
                    let shift = (b - t + SAVE_LOAD_ROW_GAP) * index as i32;
                    Rect::new(
                        l + offset.0,
                        t + offset.1 + shift,
                        r + offset.0,
                        b + offset.1 + shift,
                    )
                })
                .collect(),
            None => Vec::new(),
        };
        let backdrop_logical = save_load_table
            .as_ref()
            .and_then(|table| table.background.clone())
            .unwrap_or_default();
        let selection_logical = save_load_table
            .as_ref()
            .and_then(|table| table.widget("selection"))
            .map(|widget| match &widget.kind {
                WidgetKind::Image { image } => image.clone(),
                _ => String::new(),
            })
            .unwrap_or_default();
        // Гарнитура/цвет подписей — из тела поля правки (`edit_font msg_b`,
        // `edit_color 16768375` = тёплый жёлтый `0xFFD777`, тот же, что у строки статуса
        // экрана загрузки). Нет таблицы/поля — подписи рисуются умолчанием.
        let (save_load_face, save_load_color) = save_load_table
            .as_ref()
            .and_then(|table| table.model.widget("edit"))
            .and_then(|widget| match &widget.body {
                Body::Edit(edit) | Body::MultiEdit(edit) => {
                    Some((edit.style.font.clone(), edit.style.color))
                }
                _ => None,
            })
            .map_or((String::from("msg_b"), 0xFFD7_77), |(font, color)| {
                (font, color)
            });
        // Ресурсы CPU-пути: картинки панели и гарнитура подписей. Всё промахом —
        // панель просто рисует меньше, как и у «нет таблицы».
        let mut save_load_resources = UiResources::new();
        for logical in [&backdrop_logical, &selection_logical] {
            if logical.is_empty() {
                continue;
            }
            if let Ok(image) = assets.texture_rgba(logical) {
                save_load_resources.insert_picture(logical, image);
            }
        }
        if !save_load_face.is_empty() {
            let path = assets.font(&save_load_face);
            if let Ok(bytes) = std::fs::read(&path) {
                if let Ok(font) = crate::model::font::Font::parse(&save_load_face, &bytes) {
                    save_load_resources.insert_font(&save_load_face, font);
                }
            }
        }
        // Подписи строк панель получает от хоста ([`Self::refresh_save_slots`]); при открытии
        // каталог ещё не читался — пустой список, панель рисует подложку и всё.
        let save_load = SaveLoadPanel::new(
            // Режим 2 («загрузись или уходи») открывается СРАЗУ на панели в стратегии
            // загрузки; режим 1 приходит на неё кнопкой `save`/`load`.
            if mode == OptionsMode::LoadOnly {
                SaveLoadStrategy::Load
            } else {
                SaveLoadStrategy::Save
            },
            row_rects,
        );

        let mut view = Self {
            mode,
            offset,
            sheet: (sheet_width, sheet_height),
            frame,
            frame_logical,
            tip: load_tip_panel(assets),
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
            save_load,
            save_load_origin,
            save_load_backdrop_logical: backdrop_logical,
            save_load_selection_logical: selection_logical,
            save_load_resources,
            save_load_face,
            save_load_color: text_color(save_load_color),
            widget_sounds: WidgetSoundPlayer::default(),
        };
        view.resync(config);
        Some(view)
    }

    /// Re-centre the dialog for a canvas of `(width, height)`.
    ///
    /// ⚠️ **[ВЫВОД ПОРТА]**, and a different one from [`Self::open`]'s rounding. `sub_45CAF0`
    /// centres the child dialog in its PARENT — 800×600 for `OptionsMenu`, but the HUD's own
    /// `GameScreen.txt` sheet is `0,0,640,480`, so the level's instance would be centred in a
    /// 640×480 box. This port has no fixed interface resolution at all: `apply_anchors` and
    /// `Hud::layout` stretch every in-game sheet to the LIVE window, and every in-game hit test is
    /// in window pixels. Centring in the window is the consistent choice — the alternative would
    /// put the dialog in the top-left quadrant of a 1280×720 window.
    ///
    /// Cheap enough to call every frame: it is a compare and, at most, one shift per rectangle.
    pub fn layout(&mut self, width: i32, height: i32) {
        let offset = ((width - self.sheet.0) / 2, (height - self.sheet.1) / 2);
        if offset == self.offset {
            return;
        }
        let (dx, dy) = (offset.0 - self.offset.0, offset.1 - self.offset.1);
        for button in &mut self.buttons {
            button.hotspot.rect = Rect::new(
                button.hotspot.rect.l + dx,
                button.hotspot.rect.t + dy,
                button.hotspot.rect.r + dx,
                button.hotspot.rect.b + dy,
            );
        }
        for control in &mut self.controls {
            control.rect = Rect::new(
                control.rect.l + dx,
                control.rect.t + dy,
                control.rect.r + dx,
                control.rect.b + dy,
            );
        }
        for panel in &mut self.panels {
            panel.origin = (panel.origin.0 + dx, panel.origin.1 + dy);
        }
        // Панель сейвов переезжает вместе со всеми.
        self.save_load_origin = (self.save_load_origin.0 + dx, self.save_load_origin.1 + dy);
        for rect in &mut self.save_load.row_rects {
            *rect = Rect::new(rect.l + dx, rect.t + dy, rect.r + dx, rect.b + dy);
        }
        self.offset = offset;
    }

    /// Шов headless-прогона: вшитый при [`Self::open`] режим диалога
    /// ([`GameScene::debug_options_mode`] различает окно игрока и окно конца игры).
    #[must_use]
    pub fn mode(&self) -> OptionsMode {
        self.mode
    }

    /// Шов headless-прогона: прямоугольник ВИДИМОЙ кнопки по имени, в пикселях кадра
    /// (после [`Self::layout`]). `None` — такой кнопки нет или она невидима в текущем режиме и
    /// на текущей панели ([`button_visible`]): клик по спрятанной кнопке — то же «никуда», что у
    /// оригинала, где спрятанный виджет не получает событий. От существующего
    /// [`Self::button_rect`] отличается дважды: тот не фильтрует по видимости и не перекладывает
    /// диалог.
    pub fn visible_button_rect(&mut self, name: &str, width: i32, height: i32) -> Option<[i32; 4]> {
        self.layout(width, height);
        let button = self.buttons.iter().find(|button| {
            button.name == name && button_visible(self.mode, self.active, button.name)
        })?;
        let rect = button.hotspot.rect;
        Some([rect.l, rect.t, rect.r, rect.b])
    }

    /// Сток-волна, шов headless-прогона: ВСЕ живые кнопки диалога в текущем режиме/панели,
    /// в пикселях кадра — то, что [`crate::shell::scenes::MenuScene::buttons`] добавляет к
    /// хотспотам формы: диалог модален НАД формой, его кнопки — единственный путь из
    /// `OptionsMenu`, и без этого шва `click ui cancel` снаружи не видит цели.
    #[doc(hidden)]
    pub fn visible_buttons(&mut self, width: i32, height: i32) -> Vec<(String, [i32; 4])> {
        BUTTON_NAMES
            .iter()
            .filter_map(|name| {
                self.visible_button_rect(name, width, height)
                    .map(|rect| ((*name).to_owned(), rect))
            })
            .collect()
    }

    /// Шов headless-прогона: переложить в панель строки слотов,
    /// перечитанные хостом из каталога сейвов. Порядок — [`SAVE_SLOTS`] (save0…save7,
    /// быстрого в списке нет — см. [`SaveSlot`]); лишние/недостающие строки хоста — его
    /// ошибка, панель рисует что дали.
    #[doc(hidden)]
    pub fn refresh_save_slots(&mut self, rows: Vec<SlotRow>) {
        self.save_load.rows = rows;
    }

    /// Шов headless-прогона: отказ последней операции на панели (`None` — панель чиста).
    /// То самое «сообщение об ошибке», которое обязан оставить нечитаемый файл.
    #[doc(hidden)]
    #[must_use]
    pub fn saveload_error(&self) -> Option<&str> {
        self.save_load.error.as_deref()
    }

    /// Шов headless-прогона: показать на панели отказ (нечитаемый файл и т.п.). Хост зовёт
    /// при отказе загрузки; клик по любой строке снимает.
    #[doc(hidden)]
    pub fn set_saveload_error(&mut self, error: impl Into<String>) {
        self.save_load.error = Some(error.into());
    }

    /// Шов headless-прогона: абсолютный прямоугольник строки слота при окне
    /// `width × height` — куда рисуется `selection` и куда кликает игрок.
    #[doc(hidden)]
    pub fn slot_row_rect(&mut self, index: usize, width: i32, height: i32) -> Option<[i32; 4]> {
        self.layout(width, height);
        let rect = *self.save_load.row_rects.get(index)?;
        Some([rect.l, rect.t, rect.r, rect.b])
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
        } else if self.active == Panel::SaveLoad {
            // Панель сейвов — единственная панель, которую CPU-путь
            // рисует (модуль-док): главное меню — CPU-хост, подписи слотов обязаны быть
            // читаемы и там.
            self.render_save_load_cpu(canvas);
        }
        for index in 0..self.buttons.len() {
            let button = &self.buttons[index];
            if !button_visible(self.mode, self.active, button.name) {
                continue;
            }
            if let Some(image) = pick(&button.hotspot.images, self.draw_state(index)) {
                canvas.blit_alpha(image, button.hotspot.rect.l, button.hotspot.rect.t);
            }
        }
    }

    /// Панель `SaveLoad` как интерфейсные квады — общая эмиссия обеих
    /// дорог рисования. Подложка, маркер выбора на выбранной строке, подписи слотов и
    /// отказ последней операции.
    fn render_save_load(&self, builder: &mut UiBuilder<'_>, clip: [i32; 4]) {
        let (x, y) = self.save_load_origin;
        builder.picture(&self.save_load_backdrop_logical, x, y, clip);
        if let Some(slot) = self.save_load.selected {
            if let Some(index) = SAVE_SLOTS.iter().position(|candidate| *candidate == slot) {
                if let Some(rect) = self.save_load.row_rects.get(index) {
                    builder.picture(&self.save_load_selection_logical, rect.l, rect.t, clip);
                }
            }
        }
        for (index, row) in self.save_load.rows.iter().enumerate() {
            let Some(rect) = self.save_load.row_rects.get(index) else {
                continue;
            };
            // Подпись — одной строкой гарнитурой поля правки (`msg_b`), по вертикали
            // по центру строки. Нечитаемый занятый слот — цветом отказа (`sub_47DEA0`:
            // у такого файла имя уровня рисуется `0xC6F6DE`, читаемый — своим цветом).
            let color = if row.occupied && !row.readable {
                text_color(SAVE_LOAD_ERROR_COLOR)
            } else {
                self.save_load_color
            };
            builder.line(
                &self.save_load_face,
                &row.caption,
                rect.l + 6,
                rect.t + (rect.h() - 12) / 2,
                color,
                clip,
            );
        }
        // Отказ последней операции — под списком. У оригинала отказ `sub_47E850` молчит
        // (**[ВЫВ ПОРТА]** — сообщение порт своё), цвет — оригинальный `sub_47DEA0`
        // (`0xC6F6DE`, см. [`SAVE_LOAD_ERROR_COLOR`]).
        if let Some(error) = &self.save_load.error {
            if let Some(last) = self.save_load.row_rects.last() {
                builder.line(
                    &self.save_load_face,
                    error,
                    last.l + 6,
                    last.b + 8,
                    text_color(SAVE_LOAD_ERROR_COLOR),
                    clip,
                );
            }
        }
    }

    /// Та же эмиссия на CPU-хосте: кадр [`UiBuilder`] блютится в холст — тем же ходом,
    /// каким вопрос выхода собирает свой кадр (`QuestionBox::composite`; тот — приватный,
    /// дубликат ~30 строк честно повторён).
    fn render_save_load_cpu(&self, canvas: &mut Canvas) {
        let clip = [0, 0, canvas.w as i32, canvas.h as i32];
        let mut builder = UiBuilder::new(&self.save_load_resources);
        self.render_save_load(&mut builder, clip);
        let frame = builder.finish();
        for quad in frame.quads {
            let Some(texture) = frame.textures.get(quad.texture) else {
                continue;
            };
            let (source_w, source_h) = (texture.image.width as i32, texture.image.height as i32);
            let rgba = texture.image.rgba.as_slice();
            let [left, top, right, bottom] = quad.dst;
            for y in top.max(0)..bottom.min(canvas.h as i32) {
                for x in left.max(0)..right.min(canvas.w as i32) {
                    let (sx, sy) = (quad.src[0] + (x - left), quad.src[1] + (y - top));
                    if sx < 0 || sy < 0 || sx >= source_w || sy >= source_h {
                        continue;
                    }
                    let offset = ((sy * source_w + sx) * 4) as usize;
                    let source = match quad.blend {
                        UiBlend::Picture => {
                            let (b, g, r, a) = (
                                rgba[offset] as u32,
                                rgba[offset + 1] as u32,
                                rgba[offset + 2] as u32,
                                rgba[offset + 3] as u32,
                            );
                            (a << 24) | (r << 16) | (g << 8) | b
                        }
                        UiBlend::Glyph => {
                            let coverage = rgba[offset] as f32 / 255.0;
                            let channel = |value: f32| ((value * coverage) * 255.0 + 0.5) as u32;
                            (channel(quad.color[3]) << 24)
                                | (channel(quad.color[0]) << 16)
                                | (channel(quad.color[1]) << 8)
                                | channel(quad.color[2])
                        }
                    };
                    let index = (y as u32 * canvas.w + x as u32) as usize;
                    canvas.px[index] = skin_ui::raster::over(source, canvas.px[index]);
                }
            }
        }
    }

    /// The SAME dialog, emitted as interface quads instead of raster blits — the path the level
    /// draws through (`crate::level::ui::UiBuilder`), where every picture is addressed by its
    /// logical path out of `UiResources` rather than decoded here.
    ///
    /// Two drawing paths exist because the two hosts are different machines: the menu is a CPU
    /// [`Canvas`] scene and the level is a GPU quad pipeline. The GEOMETRY and the state are shared
    /// — both read the same rectangles and the same [`Self::values`] — so only the emit differs.
    ///
    /// The slider fill is the one place the two are not literally the same call: here the bar is
    /// clipped by shrinking the CLIP rectangle to `trunc(width * value)` columns, which is the
    /// quad pipeline's own way of saying what [`blit_clipped`] says with a column loop.
    pub fn render_ui(
        &self,
        builder: &mut crate::level::ui::UiBuilder<'_>,
        clip: crate::level::ui::Rect,
    ) {
        use crate::level::ui::intersect;
        builder.picture(&self.frame_logical, self.offset.0, self.offset.1, clip);
        match self.active.tab() {
            Some(tab) => {
                if let Some(panel) = self.panels.iter().find(|panel| panel.tab == tab) {
                    builder.picture(
                        &panel.background_logical,
                        panel.origin.0,
                        panel.origin.1,
                        clip,
                    );
                }
                for control in self.controls.iter().filter(|c| SETTINGS[c.rec].tab == tab) {
                    let value = self.values[control.rec];
                    let rect = control.rect;
                    match &control.art {
                        ControlArt::Check { .. } => {
                            let state = usize::from(value != 0.0);
                            if let Some(logical) = control.logicals.get(state) {
                                builder.picture(logical, rect.l, rect.t, clip);
                            }
                        }
                        ControlArt::Slider { .. } => {
                            let filled = (rect.w() as f32 * value) as i32;
                            if filled <= 0 {
                                continue;
                            }
                            let fill_clip =
                                intersect(clip, [rect.l, rect.t, rect.l + filled, rect.b + 1]);
                            if let Some(logical) = control.logicals.first() {
                                builder.picture(logical, rect.l, rect.t, fill_clip);
                            }
                        }
                    }
                }
            }
            // Mode 1 starts here: the tip panel, one `text` widget laid out by the very
            // machinery every other in-game screen's text goes through (`UiBuilder::screen_at` ->
            // `styled_text` -> `layout_paragraph` -> `sub_4B9F50`).
            None => {
                if self.active == Panel::Tip {
                    if let Some(tip) = &self.tip {
                        builder.screen_at(tip, self.offset.0, self.offset.1, clip);
                    }
                } else if self.active == Panel::SaveLoad {
                    // Панель сейвов — та же эмиссия, что у CPU-пути
                    // ([`Self::render_save_load_cpu`]).
                    self.render_save_load(builder, clip);
                }
            }
        }
        for index in 0..self.buttons.len() {
            let button = &self.buttons[index];
            if !button_visible(self.mode, self.active, button.name) {
                continue;
            }
            let slot = match self.draw_state(index) {
                HotspotState::Normal => 0,
                HotspotState::Hover | HotspotState::Disabled => 1,
                HotspotState::Pressed => 2,
            };
            builder.picture(
                &button.logicals[slot],
                button.hotspot.rect.l,
                button.hotspot.rect.t,
                clip,
            );
        }
    }

    /// Every logical picture path this dialog can draw, plus every face its tip panel names — a
    /// host that preloads its interface art (the level does) needs both before the first frame, or
    /// `UiBuilder` records them as missing and draws nothing.
    #[must_use]
    pub fn assets(&self) -> crate::level::ui::ScreenAssets {
        let mut assets = crate::level::ui::ScreenAssets::default();
        let mut add = |logical: &str| {
            if !logical.is_empty() {
                assets.pictures.insert(logical.to_owned());
            }
        };
        add(&self.frame_logical);
        for panel in &self.panels {
            add(&panel.background_logical);
        }
        // Арт панели сейвов + гарнитура подписей — хост, предзагружающий интерфейс,
        // обязан знать и их.
        add(&self.save_load_backdrop_logical);
        add(&self.save_load_selection_logical);
        if !self.save_load_face.is_empty() {
            assets.fonts.insert(self.save_load_face.clone());
        }
        for control in &self.controls {
            for logical in &control.logicals {
                add(logical);
            }
        }
        for button in &self.buttons {
            for logical in &button.logicals {
                add(logical);
            }
        }
        if let Some(tip) = &self.tip {
            let more = crate::level::ui::screen_assets(tip);
            assets.pictures.extend(more.pictures);
            assets.fonts.extend(more.fonts);
        }
        assets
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
    /// The active tab draws with the **pushed** picture. That is what the data forces: a tab's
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

    /// Move the mouse, with `down` telling whether the left button is HELD right now.
    ///
    /// ⛔ `down` is not a convenience: it is the difference between a button that clicks and one
    /// that cannot. `Hotspot::on_mouse` recomputes the whole state from `(inside, down)`, so a move
    /// reported as "button up" drops a pressed button back to `Hover` and the following release
    /// fires nothing. A real mouse always jitters a pixel or two between press and release, so a
    /// hard-coded `false` here made EVERY button in this dialog dead in the live game while every
    /// test — which presses and releases without moving — stayed green.
    ///
    /// An intermediate drag position goes through [`Self::set_value`], exactly like the press and
    /// the release — the original's setter is called on EVERY widget event, and for the five ⚡
    /// records that setter also hands the value to the engine, which is why a player dragging the
    /// gamma slider there watches the screen brighten continuously rather than in one step when the
    /// button comes up.
    ///
    /// ⛔ This is why the method takes a registry at all. It used to move the DRAWN knob only, and
    /// the omission was documented here as unobservable — true only for as long as the port had no
    /// engine half to poke. It has one now (`logic::options::poke_engine`), so staging on the press
    /// and the release alone would show up on screen as gamma that jumps when the mouse is released.
    pub fn on_mouse_move(
        &mut self,
        x: i32,
        y: i32,
        down: bool,
        config: &SystemConfig,
    ) -> OptionsOutcome {
        if let Some(index) = self.dragging {
            let rec = self.controls[index].rec;
            let value = self.pixel_to_value(index, x);
            self.set_value(rec, value, config);
            return OptionsOutcome::Redraw;
        }
        let mut redraw = false;
        for index in 0..self.buttons.len() {
            if !button_visible(self.mode, self.active, self.buttons[index].name) {
                continue;
            }
            let previous = self.buttons[index].hotspot.state;
            let inside = self.buttons[index].hotspot.rect.contains(x, y);
            redraw |= self.buttons[index].hotspot.on_mouse(x, y, down).redraw;
            // W2 ≙ веткам A/B `sub_4BD3E0` и уходу `sub_4BD5F0` (маппинг — у `scenes`).
            for name in widget_mouse_sounds(&self.buttons[index].sounds, previous, inside, down) {
                self.widget_sounds.play(name);
            }
        }
        if redraw {
            OptionsOutcome::Redraw
        } else {
            OptionsOutcome::Idle
        }
    }

    /// The window lost focus while the button was held: end any drag and let every button leave its
    /// pressed picture, exactly as a move with the button up would.
    ///
    /// Without this an Alt-Tab in mid-click leaves the widget drawn pressed forever — the release
    /// that would have cleared it is delivered to whatever window took the focus. The drag is
    /// dropped rather than committed: the value staged on the press stays, and no position the
    /// player never released on is written.
    pub fn on_focus_lost(&mut self, x: i32, y: i32, config: &SystemConfig) -> OptionsOutcome {
        self.dragging = None;
        self.on_mouse_move(x, y, false, config)
    }

    /// W2, диагностический шов: последние блоки `interface.seng`, запущенные кнопками
    /// диалога, в порядке запуска — тот же договор, что у `GameScene::debug_ui_log` (W1).
    #[must_use]
    pub fn debug_widget_sounds_log(&self) -> &[String] {
        self.widget_sounds.played_log()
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
        // Строка списка сейвов — выбор слота (и снятие отказа).
        // Срабатывает только при ОТЖАТОЙ кнопке мыши — выбор, а не перетаскивание.
        if self.active == Panel::SaveLoad {
            if let Some(index) = self.save_load.hit_row(x, y) {
                self.save_load.selected = Some(SAVE_SLOTS[index]);
                self.save_load.error = None;
                return OptionsOutcome::Redraw;
            }
        }
        let mut redraw = false;
        for index in 0..self.buttons.len() {
            if !button_visible(self.mode, self.active, self.buttons[index].name) {
                continue;
            }
            let previous = self.buttons[index].hotspot.state;
            let inside = self.buttons[index].hotspot.rect.contains(x, y);
            let effects = self.buttons[index].hotspot.on_mouse(x, y, true);
            redraw |= effects.redraw;
            for name in widget_mouse_sounds(&self.buttons[index].sounds, previous, inside, true) {
                self.widget_sounds.play(name);
            }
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
            if !button_visible(self.mode, self.active, self.buttons[index].name) {
                continue;
            }
            // `Hotspot::on_release` raises `redraw` unconditionally, so a real change is measured
            // from the state itself -- otherwise every release anywhere on screen would repaint.
            let before = self.buttons[index].hotspot.state;
            let effects = self.buttons[index].hotspot.on_release(x, y);
            redraw |= self.buttons[index].hotspot.state != before;
            if effects.play_click {
                // W2 ≙ ветка C `sub_4BD3E0`: клик играет слот normal (у шипнутых опций
                // колонка пуста — тишина, это данные).
                if let Some(name) = widget_release_sound(&self.buttons[index].sounds, true) {
                    self.widget_sounds.play(name);
                }
            }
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
            // `ok` панели сейвов ≙ `sub_47FA60` — исполнить стратегию
            // с выбранным слотом. Выбора нет — отказ (≙ `sub_47E850`, «пустое имя → отказ»;
            // текст его отказа не снят, порт пишет свой и рисует его на панели).
            "ok" if self.active == Panel::SaveLoad => {
                return match self.save_load.selected {
                    None => {
                        self.save_load.error = Some(String::from("Слот не выбран."));
                        OptionsOutcome::Redraw
                    }
                    Some(slot) => match self.save_load.strategy {
                        SaveLoadStrategy::Save => OptionsOutcome::SaveSlot(slot),
                        SaveLoadStrategy::Load => OptionsOutcome::LoadSlot(slot),
                    },
                };
            }
            // `sub_4811A0` = Apply, ending in `sub_48F120(1)`: the WHOLE registry goes to the file,
            // every registered key, not only the touched ones. A write failure is reported and
            // swallowed -- a read-only profile directory must not kill the game.
            "ok" => {
                // ⛔ Режим 2 сюда не доходит: его активная панель — всегда `SaveLoad`, и `ok`
                // уходит в первый рычаг этого match (выбор слота → [`OptionsOutcome::LoadSlot`]),
                // как и вело KDR-71 «ok режима 2 грузит». Реестр настроек на панели сейвов
                // не применяется и не пишется.
                self.wrapper.apply(config);
                if let Err(error) = config.save() {
                    eprintln!("kdr: could not write system.cfg ({error})");
                }
                match self.mode {
                    OptionsMode::Options => OptionsOutcome::Close,
                    // §5.3: in mode 1 `ok` applies and drops back to the tip page.
                    // (Режим 2 вышел выше — применять ему нечего.)
                    OptionsMode::InGame => {
                        self.active = Panel::Tip;
                        OptionsOutcome::Redraw
                    }
                    // Недостижимо: LoadOnly обслужен первым рычагом (панель сейвов).
                    OptionsMode::LoadOnly => OptionsOutcome::Redraw,
                }
            }
            // `save`/`load` (коды +124/+128 ≙ `sub_4809B0`
            // `setStrategy(1)`/`(2)`) открывают панель `SaveLoad` в своей стратегии. Хост на
            // исходе [`OptionsOutcome::SaveLoadOpened`] перечитывает строки слотов — файлы
            // могли измениться с прошлого показа.
            "save" if self.mode == OptionsMode::InGame => {
                self.active = Panel::SaveLoad;
                self.save_load.strategy = SaveLoadStrategy::Save;
                self.save_load.error = None;
                OptionsOutcome::SaveLoadOpened
            }
            "load" if self.mode == OptionsMode::InGame => {
                self.active = Panel::SaveLoad;
                self.save_load.strategy = SaveLoadStrategy::Load;
                self.save_load.error = None;
                OptionsOutcome::SaveLoadOpened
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
            // `exit` (+116): ask `mm_exitfromgame` first (`sub_47A9C0`), and only a yes writes
            // `OptionsScreen+160 = 1` and tears the level down (§5.2). The question is the HOST's
            // to run -- it cannot block here.
            "exit" => OptionsOutcome::ConfirmExit,
            // `save`/`load` need the `SaveLoad` panel and save games, and this port has neither.
            // They stay VISIBLE (mode 1 shows them, and hiding them would be a second divergence)
            // and inert; answering `Close` would silently turn them into `back`.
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

    /// The screen rectangle one record's widget occupies, or `None` if the shipped page carries no
    /// such widget.
    ///
    /// Exists for [`crate::shell::scenes`]'s own test, which drives this dialog from the OUTSIDE
    /// (through `MenuScene`, as a player does) and therefore has no other way to aim a click at a
    /// checkbox — the alternative is a hard-coded pair of pixels that silently stops meaning
    /// anything the day the table changes.
    #[cfg(test)]
    pub(crate) fn control_rect(&self, rec: usize) -> Option<Rect> {
        self.controls
            .iter()
            .find(|control| control.rec == rec)
            .map(|control| control.rect)
    }

    /// One record's DRAWN position, in slider units — what [`Self::values`] holds. For the tests
    /// that need to prove a staged-but-unapplied edit survived something, which is invisible from
    /// the registry by construction (a setter never writes it).
    #[cfg(test)]
    #[must_use]
    pub(crate) fn staged_value(&self, rec: usize) -> f32 {
        self.values[rec]
    }

    /// The screen rectangle of one named button, for the same outside-in tests as
    /// [`Self::control_rect`].
    #[cfg(test)]
    pub(crate) fn button_rect(&self, name: &str) -> Option<Rect> {
        self.buttons
            .iter()
            .find(|button| button.name == name)
            .map(|button| button.hotspot.rect)
    }

    /// The page currently open, and whether any button is drawn HELD.
    ///
    /// Both exist for the click tests the hosts ([`crate::shell::scenes`],
    /// [`crate::level::scene`]) drive from the outside, as a player does: from there the outcome of
    /// a tab click is invisible, and so is a button left stuck in its pressed picture after an
    /// Alt-Tab.
    #[cfg(test)]
    pub(crate) fn panel(&self) -> Panel {
        self.active
    }

    /// `true` while some button's hotspot sits in [`HotspotState::Pressed`]. The active tab is NOT
    /// counted: it only DRAWS pressed ([`Self::draw_state`]), its hotspot is not.
    #[cfg(test)]
    pub(crate) fn any_button_held(&self) -> bool {
        self.buttons
            .iter()
            .any(|button| button.hotspot.state == HotspotState::Pressed)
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

/// ⚠️ **[ВЫВОД ПОРТА, не доказано]** WHICH of the 22 shipped hints the panel shows.
///
/// The selector is `OptionsScreen::TipOfTheDay` slot 17 (`sub_480E70`, 775 bytes), which recon
/// never read — so "first? random? a counter in the registry?" is genuinely open
/// (`crates/kdgame/src/logic/tips.rs`'s own module doc says the same). This port takes the FIRST
/// tip, deterministically: a random one would make every screenshot and every test unrepeatable,
/// and a counter would need a persistence slot the config has no key for.
const TIP_INDEX: usize = 0;

/// `Scripts/interface/TipOfTheDay.txt` with its single `tip` widget carrying the hint.
///
/// The sheet is `55,78,417,366` — the same box the four settings pages use — and its one widget is
/// a `text` at `65,78,407,366`, face `mila_s`, colour `65280`, `hcenter|vcenter`. All of that is
/// the DATA's; the only thing written here is the string, exactly as `sub_480E70` would.
fn load_tip_panel(assets: &Assets) -> Option<crate::logic::interface::Screen> {
    let bytes = std::fs::read(assets.screen_file("TipOfTheDay")).ok()?;
    let mut screen = crate::logic::interface::Screen::parse("TipOfTheDay.txt", &bytes).ok()?;
    let tips = crate::logic::tips::Tips::load(assets).ok()?;
    // The authored `text_text` is the placeholder `tip of the day`; leaving it up would print
    // English scaffolding at the player, so a table with no usable hint clears it instead.
    let text = tips.get(TIP_INDEX).unwrap_or_default().to_owned();
    crate::level::scene::set_widget_text(&mut screen, "tip", text);
    Some(screen)
}

/// The tables are CP1251; reading them as UTF-8 fails outright on every screen carrying Cyrillic.
fn load_screen(assets: &Assets, name: &str) -> Option<Screen> {
    let bytes = std::fs::read(assets.screen_file(name)).ok()?;
    Screen::parse_bytes(&format!("{name}.txt"), &bytes).ok()
}

/// `decode_picture`, never the raw `decode` — this dialog's own art carries the source colour
/// key like every other 2D picture does, and it was the last loader in the shell still missing it.
///
/// **[ДИЗ]** the key is `RGB(0,255,255)` and the original sets it on the SURFACE
/// (`0x4BCA70`: `GetPixelFormat` → `dwGBitMask | dwBBitMask` → `SetColorKey(DDCKEY_SRCBLT)`), so
/// it applies to whatever a 2D blit reads — including these files. **[ДАН]** `frame.tga` carries
/// 1298 key pixels, `cancel_n.tga` 91, `ok_n.tga` 76; before this call they were painted as solid
/// cyan, which is what the owner photographed on 2026-08-14 along the frame's edge and around the
/// `ОК`/`ОТМЕНА` buttons.
///
/// ⚠️ Found by MERGING, not by testing: `shell::scenes`'s loader was keyed in the same round and
/// its own end-to-end test asserts a cyan-free frame — but the assertion only reached this dialog
/// once both branches sat in one tree. A per-branch gate cannot see a seam it does not span.
fn load_tga(assets: &Assets, rel: &str) -> Option<Canvas> {
    skin_ui::tga::decode_picture(&std::fs::read(assets.asset(rel)).ok()?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::config::testing::ScratchConfigDir;
    use crate::core::config::Setting;
    use std::path::PathBuf;

    /// The shipped-data harness the neighbouring `shell::scenes` tests use: skip cleanly when the
    /// proprietary tree is not mounted, but do NOT let a present-but-broken tree pass silently.
    fn open_mode(mode: OptionsMode, config: &SystemConfig) -> Option<OptionsScreenView> {
        let base = crate::test_support::paths::game_dir();
        if !base.exists() {
            eprintln!("skip: {} is not mounted", base.display());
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
        view.on_mouse_move(x, y, false, &*config);
        view.on_mouse_down(x, y, config);
        view.on_mouse_up(x, y, config)
    }

    fn centre(rect: Rect) -> (i32, i32) {
        ((rect.l + rect.r) / 2, (rect.t + rect.b) / 2)
    }

    // -- 1. The layout ---------------------------------------------------------------------------

    /// Ten buttons and exactly 25 controls, whose records are `0..25` with no gap and no repeat.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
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

    /// W2: звуки кнопок диалога опций. Шипнутый `OptionsScreen.txt` несёт ТОЛЬКО колонку
    /// `button_sound_pushed` — наведение и отпускание молчат (слоты selected/normal пусты, у
    /// оригинала это NULL-слоты), нажатие играет именованный блок. Это данные, а не умолчание
    /// кода: маппинг веток A/B/C — в `shell::scenes` (разведка R2a).
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn widget_sounds_of_the_dialog_follow_the_pushed_column() {
        let config = SystemConfig::default();
        let Some(view) = open_mode(OptionsMode::Options, &config) else {
            return;
        };
        let mut view = view;
        let mut config = config;

        // `cancel`: hover — тишина, нажатие — блок, отпускание — тишина.
        let (x, y) = centre(button(&view, "cancel"));
        view.on_mouse_move(x, y, false, &config);
        assert!(
            view.widget_sounds.played_log().is_empty(),
            "hover без колонки selected — тишина"
        );
        view.on_mouse_down(x, y, &mut config);
        assert_eq!(view.widget_sounds.played_log(), ["options_button_cancel"]);
        view.on_mouse_up(x, y, &mut config);
        assert_eq!(
            view.widget_sounds.played_log(),
            ["options_button_cancel"],
            "release без колонки normal — тишина"
        );

        // Вкладка `audio` — свой блок `options_top_button` на нажатии.
        let (x, y) = centre(button(&view, "audio"));
        view.on_mouse_move(x, y, false, &config);
        view.on_mouse_down(x, y, &mut config);
        assert_eq!(
            view.widget_sounds.played_log(),
            ["options_button_cancel", "options_top_button"]
        );
    }

    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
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
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn the_shared_rectangle_belongs_to_ok_in_mode_zero_and_to_back_in_mode_one() {
        // This test presses `ok`, and `ok` writes a file -- see [`ScratchConfigDir`].
        let _scratch = ScratchConfigDir::new("shared-rect");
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

        // Mode 1 ON THE TIP PAGE: the very same pixel is `back` -- it closes WITHOUT applying.
        let mut config = SystemConfig::default();
        let mut view = open_mode(OptionsMode::InGame, &config).expect("mounted above");
        assert_eq!(view.active, Panel::Tip, "mode 1 opens on the tip page");
        view.set_value(0, 0.0, &config);
        assert_eq!(click(&mut view, x, y, &mut config), OptionsOutcome::Close);
        assert_eq!(
            config.get_str("game.marks_on_walls"),
            None,
            "`back` is controller->slot1() alone -- it never runs Apply"
        );

        // And the save/load strips are dead in mode 0, live in mode 1.
        assert!(!button_visible(OptionsMode::Options, Panel::Video, "save"));
        assert!(!button_visible(OptionsMode::Options, Panel::Video, "load"));
        assert!(button_visible(OptionsMode::InGame, Panel::Tip, "save"));
        assert!(button_visible(OptionsMode::InGame, Panel::Tip, "load"));
        // Mode 2 hides the tabs and keeps ok/cancel.
        assert!(!button_visible(
            OptionsMode::LoadOnly,
            Panel::SaveLoad,
            "video"
        ));
        assert!(button_visible(OptionsMode::LoadOnly, Panel::SaveLoad, "ok"));
        assert!(button_visible(OptionsMode::Options, Panel::Video, "video"));
    }

    /// Mode 1's own button set ON THE TIP PAGE, by CLICKING rather than by asking
    /// [`button_visible`]: `back` and `exit` answer, `save`/`load` open the save-slot panel
    /// and the
    /// `ok`/`cancel` pair that shares their rectangles cannot be reached while the tip page is up.
    ///
    /// ⚠️ "while the tip page is up" is the whole point — see
    /// [`the_ingame_bottom_pair_follows_the_panel`]. This test used to claim the pair was
    /// unreachable in mode 1 *at all*, and that claim is what made a settings change made in the
    /// in-game menu impossible to apply.
    ///
    /// [`the_ingame_bottom_pair_follows_the_panel`]: tests::the_ingame_bottom_pair_follows_the_panel
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn in_the_ingame_mode_the_four_level_buttons_are_live_and_ok_cancel_are_not() {
        let mut config = SystemConfig::default();
        let Some(mut view) = open_mode(OptionsMode::InGame, &config) else {
            return;
        };
        // `back` -- the dialog is finished, and nothing was applied.
        let (x, y) = centre(button(&view, "back"));
        assert_eq!(click(&mut view, x, y, &mut config), OptionsOutcome::Close);

        // `exit` -- the host is asked to put the question up. NOT `Close`: answering `Close` here
        // would silently turn "leave the game" into "go back to the level".
        let mut view = open_mode(OptionsMode::InGame, &config).expect("mounted above");
        let (x, y) = centre(button(&view, "exit"));
        assert_eq!(
            click(&mut view, x, y, &mut config),
            OptionsOutcome::ConfirmExit
        );
        assert_ne!(
            click(&mut view, x, y, &mut config),
            OptionsOutcome::Close,
            "`exit` must never close the dialog on its own"
        );

        // `save` and `load` are on screen (mode 1 shows them) and each OPENS the save-slot
        // panel in its own strategy (KDR-147 P9 волна 3 ≙ `setStrategy(1)`/`(2)`); the
        // host re-reads the slot rows on the returned `SaveLoadOpened`. `ok` with nothing
        // selected refuses on the panel (≙ `sub_47E850`'s «пустое имя → отказ»).
        for (name, strategy) in [
            ("save", SaveLoadStrategy::Save),
            ("load", SaveLoadStrategy::Load),
        ] {
            let mut view = open_mode(OptionsMode::InGame, &config).expect("mounted above");
            assert!(button_visible(OptionsMode::InGame, view.active, name));
            let (x, y) = centre(button(&view, name));
            assert_eq!(
                click(&mut view, x, y, &mut config),
                OptionsOutcome::SaveLoadOpened,
                "{name}"
            );
            assert_eq!(
                view.active,
                Panel::SaveLoad,
                "{name}: панель сейвов открыта"
            );
            assert_eq!(view.save_load.strategy, strategy, "{name}");
            let (x, y) = centre(button(&view, "ok"));
            assert_eq!(
                click(&mut view, x, y, &mut config),
                OptionsOutcome::Redraw,
                "{name}: `ok` без выбора — отказ на панели, не смена сцены"
            );
            assert_eq!(view.saveload_error(), Some("Слот не выбран."), "{name}");
        }

        // The other side: while the TIP page is up, `ok` and `cancel` share their rectangles with
        // `back`/`exit` and lose -- clicking `cancel`'s rectangle hit `exit` above, and staging a
        // record then clicking `ok`'s rectangle applies NOTHING.
        assert_eq!(view.active, Panel::Tip);
        view.set_value(0, 0.0, &config);
        let mut config = SystemConfig::default();
        let (x, y) = centre(button(&view, "ok"));
        assert_eq!(click(&mut view, x, y, &mut config), OptionsOutcome::Close);
        assert_eq!(
            config.get_str("game.marks_on_walls"),
            None,
            "that rectangle is `back` on the tip page, and `back` never runs Apply"
        );
        assert!(!button_visible(OptionsMode::InGame, Panel::Tip, "ok"));
        assert!(!button_visible(OptionsMode::InGame, Panel::Tip, "cancel"));
    }

    /// ⛔ **THE GATE OF THIS FIX.** Measured on the running original: in the in-game menu the bottom
    /// pair follows the PANEL. On the tip page it is `НАЗАД`/`ВЫХОД`; click any of the four tabs and
    /// the very same two rectangles become `ОК`/`ОТМЕНА`, and `ОК` there really does write the
    /// settings.
    ///
    /// Before this, the port kept `back`/`exit` for the whole of mode 1, so a hidden-movement
    /// checkbox changed mid-level could not be applied by any click that existed — which is exactly
    /// what a live run found. The click path is exercised end to end (tab, checkbox, `ok`) rather
    /// than asking [`button_visible`], because the defect was in what the CLICK reached.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn the_ingame_bottom_pair_follows_the_panel() {
        // `ok` writes a file -- see [`ScratchConfigDir`].
        let _scratch = ScratchConfigDir::new("ingame-pair");
        let mut config = SystemConfig::default();
        let Some(mut view) = open_mode(OptionsMode::InGame, &config) else {
            return;
        };

        // The tip page: the level pair, not the settings pair.
        assert!(button_visible(OptionsMode::InGame, Panel::Tip, "back"));
        assert!(!button_visible(OptionsMode::InGame, Panel::Tip, "ok"));

        // Click the `camera` tab -- the pair swaps over, on every one of the four tabs.
        let (tab_x, tab_y) = centre(button(&view, "camera"));
        click(&mut view, tab_x, tab_y, &mut config);
        assert_eq!(view.active, Panel::Camera);
        for panel in [Panel::Video, Panel::Audio, Panel::System, Panel::Camera] {
            assert!(
                button_visible(OptionsMode::InGame, panel, "ok"),
                "{panel:?}: a settings tab shows ok/cancel"
            );
            assert!(
                !button_visible(OptionsMode::InGame, panel, "back"),
                "{panel:?}: ...and hides back/exit"
            );
        }

        // Uncheck "show the enemy's moves" (rec 15) and press `ok` -- the key must reach the config.
        const ENEMY_MOVE_REC: usize = 15;
        let (check_x, check_y) = centre(control(&view, ENEMY_MOVE_REC));
        click(&mut view, check_x, check_y, &mut config);
        assert_eq!(view.values[ENEMY_MOVE_REC], 0.0, "the box is now unchecked");

        let (ok_x, ok_y) = centre(button(&view, "ok"));
        assert_eq!(
            click(&mut view, ok_x, ok_y, &mut config),
            OptionsOutcome::Redraw,
            "mode 1's `ok` applies and drops back to the tip page -- it does not close"
        );
        assert_eq!(
            config.get_str("game.hidden_movement.enemy_related.move"),
            Some("0"),
            "⛔ THE DEFECT: `ok` on a tab of the in-game menu must reach the settings"
        );
        // ...and having applied, mode 1 is back on the tip page, so the pair swaps back.
        assert_eq!(view.active, Panel::Tip);
        assert!(button_visible(OptionsMode::InGame, view.active, "back"));
    }

    /// Mode 1 opens on `TipOfTheDay`, and that panel is a real sheet carrying a real shipped hint —
    /// the DRAWING of it is `crate::level::scene`'s, but the content is decided here.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn the_ingame_mode_opens_on_a_tip_panel_carrying_the_first_shipped_hint() {
        let config = SystemConfig::default();
        let Some(view) = open_mode(OptionsMode::InGame, &config) else {
            return;
        };
        assert_eq!(view.active, Panel::Tip);
        let tip = view.tip.as_ref().expect("TipOfTheDay.txt must load");
        let crate::logic::interface::Body::Text(style) =
            &tip.widget("tip").expect("the `tip` widget").body
        else {
            panic!("`tip` must be a text widget");
        };
        assert_eq!(style.font, "mila_s");
        assert_eq!(style.color, 65280);
        // ⚠️ [ВЫВОД ПОРТА] the FIRST tip -- see `TIP_INDEX`.
        assert_eq!(TIP_INDEX, 0);
        assert!(style.text.starts_with("Если ваш персонаж"));
        assert_ne!(
            style.text, "tip of the day",
            "the authored placeholder must have been overwritten"
        );
        // The tip box is `65,78,407,366`, which is NOT the page sheet `55,78,417,366`.
        assert_eq!(tip.sheet.bounds(), (55, 78, 417, 366));
        // ...and every face the panel names is offered to a host that preloads.
        assert!(view.assets().fonts.contains("mila_s"));
    }

    /// A click on `save`'s rectangle in mode 0 must reach nothing at all — it is hidden.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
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

    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn clicking_a_checkbox_flips_the_drawn_state_but_reaches_the_registry_only_on_ok() {
        let _scratch = ScratchConfigDir::new("checkbox");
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
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn a_drag_only_stages_and_only_the_immediate_records_take_a_backup() {
        let _scratch = ScratchConfigDir::new("drag-stages");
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
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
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

    // -- 6b. The fill width, in exact pixels ------------------------------------------------------

    /// ⛔ **`trunc`, never `round`.** The disassembler reads the knob's pixel count as
    /// `0x4BDA1E mulss xmm0,[edi+0x40]; cvttss2si` — a truncation toward zero — and this is the only
    /// place in the whole dialog where that instruction is reproduced at all. Both drawing paths are
    /// pinned, because the two hosts compute the same number in two different ways.
    ///
    /// The value is chosen so the two rules DISAGREE: pixel 10 of the 130-px track quantizes to
    /// `0.075` on gamma's `0.025` grid, and `130 * 0.075 = 9.75` — nine columns truncated, ten
    /// rounded. A value that happened to land on a whole pixel would let a rounding version pass.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn the_slider_fill_truncates_the_column_count_it_never_rounds_it() {
        let mut config = SystemConfig::default();
        let Some(mut view) = open_mode(OptionsMode::Options, &config) else {
            return;
        };
        let rect = control(&view, 7);
        assert_eq!(rect.w(), 130, "every slider's region is 130 px wide");
        view.on_mouse_down(rect.l + 10, rect.t + 1, &mut config);
        view.on_mouse_up(rect.l + 10, rect.t + 1, &mut config);
        assert_eq!(view.values[7], 0.075);
        assert_eq!(rect.w() as f32 * view.values[7], 9.75, "the awkward number");

        // 1. The raster path (`draw_control` -> `blit_clipped`), counted in painted columns.
        //
        // ⚠️ The measurement runs against an OPAQUE stand-in for `progress.tga`, not the shipped
        // art: the real bar's left end is rounded, so two of its first nine columns are fully
        // transparent and counting painted pixels there would measure the PICTURE rather than the
        // clip rule. The geometry under test -- how many columns `draw_control` offers the blit --
        // is the same either way.
        let index = view
            .controls
            .iter()
            .position(|control| control.rec == 7)
            .expect("gamma");
        let mut bar = Canvas::new(131, 15);
        bar.px.fill(0xFFFF_FFFF);
        view.controls[index].art = ControlArt::Slider { bar: Some(bar) };
        let mut canvas = Canvas::new(SCREEN_WIDTH as u32, SCREEN_HEIGHT as u32);
        view.draw_control(&mut canvas, &view.controls[index]);
        let painted = (0..rect.w())
            .filter(|dx| (rect.t..rect.b).any(|y| canvas.get((rect.l + dx) as u32, y as u32) != 0))
            .count() as i32;
        assert_eq!(
            painted, 9,
            "trunc(130 * 0.075) = 9 columns; rounding would have painted 10"
        );
        assert_ne!(painted, 10);

        // 2. The quad path (`render_ui`), whose fill is a narrowed CLIP rectangle rather than a
        // column loop -- so the same number has to be measured on the emitted quad.
        let assets = Assets::new(crate::test_support::paths::game_dir());
        let mut resources = crate::level::ui::UiResources::default();
        for logical in view.assets().pictures {
            if let Ok(image) = assets.texture_rgba(&logical) {
                resources.insert_picture(&logical, image);
            }
        }
        let mut builder = crate::level::ui::UiBuilder::new(&resources);
        view.render_ui(&mut builder, [0, 0, SCREEN_WIDTH, SCREEN_HEIGHT]);
        let frame = builder.finish();
        let track = view.controls[index]
            .logicals
            .first()
            .expect("the bar's logical path");
        assert!(track.ends_with("progress.tga"), "{track}");
        let texture = frame
            .textures
            .iter()
            .position(|texture| &texture.key == track)
            .expect("the bar's texture must be in the frame");
        // Ten sliders share this one picture, so the gamma one is found by its own corner.
        let quad = frame
            .quads
            .iter()
            .find(|quad| quad.texture == texture && quad.dst[0] == rect.l && quad.dst[1] == rect.t)
            .expect("the gamma bar must have been emitted");
        assert_eq!(
            quad.dst[2] - quad.dst[0],
            9,
            "the clip rectangle carries the same truncated width"
        );
        assert_ne!(quad.dst[2] - quad.dst[0], 10);
    }

    // -- 6c. `ok` reaches the DISK ----------------------------------------------------------------

    /// ⛔ `ok` is `sub_4811A0`, and its last act is `sub_48F120(1)`: the WHOLE registry goes to the
    /// FILE, every registered key, with no "was this one changed" test anywhere in it
    /// Every other test in this module stops at the
    /// in-memory registry, so none of them can see an `ok` that never reaches the disk.
    ///
    /// [`ScratchConfigDir`] redirects that write at a directory this test owns.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn ok_writes_the_whole_registry_to_the_settings_file() {
        let scratch = ScratchConfigDir::new("options-ok");
        let mut config = SystemConfig::default();
        let Some(mut view) = open_mode(OptionsMode::Options, &config) else {
            return;
        };
        let path = scratch.file();
        assert!(!path.exists(), "nothing has been written yet");

        // `marks` (rec 0) is registered as 1; click it off.
        let (x, y) = centre(control(&view, 0));
        view.on_mouse_down(x, y, &mut config);
        view.on_mouse_up(x, y, &mut config);
        assert_eq!(view.values[0], 0.0);
        assert!(
            !path.exists(),
            "staging a widget must not touch the file -- only `ok` writes"
        );

        let (ok_x, ok_y) = centre(button(&view, "ok"));
        assert_eq!(
            click(&mut view, ok_x, ok_y, &mut config),
            OptionsOutcome::Close
        );

        let text = std::fs::read_to_string(&path).expect("`ok` must have written system.cfg");
        assert!(
            text.contains("game.marks_on_walls \"0\""),
            "the edited key must be in the file:\n{text}"
        );
        // ...and it is the WHOLE registry, not just the key the player touched.
        let lines = text.split("\r\n").filter(|line| !line.is_empty()).count();
        assert_eq!(
            lines,
            crate::core::config::DEFAULTS.len(),
            "sub_48F120 walks every registered key"
        );
        let reloaded = SystemConfig::load();
        assert_eq!(reloaded.int("game.marks_on_walls"), 0);
        assert_eq!(
            reloaded.int("system.video.bpp"),
            32,
            "an untouched key was written at its registered default"
        );
    }

    // -- 7. cancel --------------------------------------------------------------------------------

    /// `cancel` must do BOTH halves: `sub_4800C0` puts the registry back, and the four tab
    /// resynchronizations put the widgets back.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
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

    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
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

    /// ⛔ P0: the same tab click, driven the way a hand drives it — with the mouse MOVING while the
    /// button is held.
    ///
    /// `on_mouse_move` used to report a hard-coded "button up", which put the pressed tab back into
    /// `Hover`, and `Hotspot::on_release` fires out of `Pressed` alone. One pixel of tremor was
    /// enough to make every button of this dialog dead in the live game; [`click`] above never
    /// moves, which is exactly why it never saw it.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn a_tab_switches_even_when_the_mouse_trembles_between_press_and_release() {
        let mut config = SystemConfig::default();
        let Some(mut view) = open_mode(OptionsMode::Options, &config) else {
            return;
        };
        let audio_index = view
            .buttons
            .iter()
            .position(|button| button.name == "audio")
            .expect("tab button");
        let (x, y) = centre(button(&view, "audio"));
        assert_eq!(view.active, Panel::Video);

        view.on_mouse_move(x, y, false, &config);
        view.on_mouse_down(x, y, &mut config);
        assert_eq!(
            view.buttons[audio_index].hotspot.state,
            HotspotState::Pressed
        );
        // The tremor: one pixel, button still held.
        view.on_mouse_move(x + 1, y, true, &config);
        assert_eq!(
            view.buttons[audio_index].hotspot.state,
            HotspotState::Pressed,
            "a move with the button HELD must not un-press it"
        );
        assert_eq!(
            view.on_mouse_up(x + 1, y, &mut config),
            OptionsOutcome::Redraw
        );
        assert_eq!(view.active, Panel::Audio);
    }

    /// The other side, and the reason the fix cannot simply ignore moves: a press dragged OFF the
    /// tab and released outside switches nothing.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn a_press_dragged_off_a_tab_and_released_outside_switches_nothing() {
        let mut config = SystemConfig::default();
        let Some(mut view) = open_mode(OptionsMode::Options, &config) else {
            return;
        };
        let (x, y) = centre(button(&view, "audio"));
        view.on_mouse_move(x, y, false, &config);
        view.on_mouse_down(x, y, &mut config);
        // Off the button entirely -- the dialog's own bottom-right corner carries no widget.
        let (off_x, off_y) = (view.offset.0 + 5, view.offset.1 + 5);
        assert!(view.button_rect("audio").expect("tab").contains(x, y));
        assert!(!view
            .button_rect("audio")
            .expect("tab")
            .contains(off_x, off_y));
        view.on_mouse_move(off_x, off_y, true, &config);
        // `Idle`, not even a repaint: the move off the rectangle already gave the highlight back,
        // so the release changes no state at all.
        assert_eq!(
            view.on_mouse_up(off_x, off_y, &mut config),
            OptionsOutcome::Idle
        );
        assert_ne!(
            view.active,
            Panel::Audio,
            "a release outside the tab must not open it"
        );
        assert_eq!(view.active, Panel::Video);
    }

    /// Alt-Tab with the button held: the `Released` edge goes to another window, so the dialog has
    /// to drop the press itself or the button stays drawn pressed for good.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn losing_the_focus_leaves_no_button_pressed_and_no_drag_running() {
        let mut config = SystemConfig::default();
        let Some(mut view) = open_mode(OptionsMode::Options, &config) else {
            return;
        };
        let (x, y) = centre(button(&view, "cancel"));
        view.on_mouse_move(x, y, false, &config);
        view.on_mouse_down(x, y, &mut config);
        assert!(view.any_button_held());

        view.on_focus_lost(x, y, &config);
        assert!(
            !view.any_button_held(),
            "the pressed picture must not survive an Alt-Tab"
        );
        assert_eq!(view.dragging, None);
        // ...and the release that comes back with the focus belongs to no press any more.
        view.on_mouse_up(x, y, &mut config);
        assert_ne!(
            view.active,
            Panel::Audio,
            "a cancelled press must not act on return"
        );

        // The same for a slider: the drag ends, and the value stays where the PRESS staged it.
        // (`dragging` indexes `controls`, not the record: gamma is record 7, control 5.)
        let rect = control(&view, 7);
        let gamma = view
            .controls
            .iter()
            .position(|control| control.rec == 7)
            .expect("the gamma slider");
        assert_eq!(gamma, 5);
        view.on_mouse_down(rect.l, rect.t + 1, &mut config);
        assert_eq!(view.dragging, Some(gamma));
        assert_eq!(view.values[7], 0.0);
        view.on_focus_lost(rect.r - 1, rect.t + 1, &config);
        assert_eq!(view.dragging, None);
        assert_eq!(
            view.values[7], 0.0,
            "the position the player never released on is not committed"
        );
    }

    // -- 9. The renderer actually puts pixels down ------------------------------------------------

    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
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

    // -- 10. The bars as the PLAYER sees them, after presentation ---------------------------------

    /// The Canvas column a physical screen column samples, modelling the presentation exactly:
    /// `window.rs`'s fullscreen triangle spans the letterboxed viewport with `uv = 0..1`, and the
    /// sampler is `FilterMode::Nearest`, so the sampled texel is `floor(uv * size)` taken at the
    /// screen pixel's CENTRE.
    fn sampled_texel(viewport: skin_ui::window::Viewport, x: u32, y: u32) -> (u32, u32) {
        let u = (f64::from(x - viewport.x) + 0.5) / f64::from(viewport.width);
        let v = (f64::from(y - viewport.y) + 0.5) / f64::from(viewport.height);
        (
            (u * f64::from(viewport.logical_size.0)) as u32,
            (v * f64::from(viewport.logical_size.1)) as u32,
        )
    }

    /// `[(colour, run length), …]` of a row of pixels.
    fn runs(row: &[u32]) -> Vec<(u32, usize)> {
        let mut out: Vec<(u32, usize)> = Vec::new();
        for &pixel in row {
            match out.last_mut() {
                Some((colour, len)) if *colour == pixel => *len += 1,
                _ => out.push((pixel, 1)),
            }
        }
        out
    }

    /// The bar's own black separator, `progress.tga`'s only structural colour. The bars themselves
    /// are NOT one flat colour (`ffaf1414` with an `ffe01717` highlight column at the far end) and
    /// one bar even has a transparent column that shows the panel through, so "a bar" can only be
    /// defined as "everything between two separators", never as "a run of one colour".
    const SEPARATOR: u32 = 0xFF00_0000;

    /// Widths of the stretches between separators, and of the separators themselves.
    ///
    /// ⚠️ The picture's first two and last columns are transparent, so the first and last stretch
    /// are the panel showing through rather than bars — the caller drops them.
    fn bars_and_separators(row: &[u32]) -> (Vec<usize>, Vec<usize>) {
        let classified: Vec<u32> = row
            .iter()
            .map(|pixel| u32::from(*pixel == SEPARATOR))
            .collect();
        let mut bars = Vec::new();
        let mut separators = Vec::new();
        for (is_separator, len) in runs(&classified) {
            if is_separator == 1 {
                separators.push(len);
            } else {
                bars.push(len);
            }
        }
        (bars, separators)
    }

    /// **The defect of the 2026-08-14 live run, measured on a real frame** ("the progress bars
    /// in the settings are drawn unevenly").
    ///
    /// The art is uneven ON PURPOSE — `progress.tga` has 21 bars growing `3,3,3,3,3,3,4,4,4,4,4,
    /// 5,5,5,5,6,6,6,7,7,15` px with 1 px separators, and that is the shipped scale, not a bug. What
    /// WAS a bug is that presenting the 800×600 Canvas at a fractional scale re-cut that pattern:
    /// at the old 1280×720 default (×1.2) the six leading 3 px bars came out `3,3,4,4,4,3` and the
    /// separators `1,2,1,1,1,1` (`docs/bugs/2026-08-14-slider-measurement.md` §1.2).
    ///
    /// So this measures the bar TWICE — in the Canvas and again after the nearest-resample onto the
    /// screen — and requires every screen run to be exactly `k ×` its Canvas run. That can only hold
    /// while `letterbox` snaps to a whole `k`; it fails on the ×1.2 viewport this replaces.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn on_screen_the_slider_bars_are_the_art_multiplied_by_a_whole_scale() {
        use skin_ui::window::letterbox;

        let config = SystemConfig::default();
        let Some(mut view) = open_mode(OptionsMode::Options, &config) else {
            return;
        };
        // Gamma (record 7), pushed all the way right so all 21 bars are lit. Written directly
        // because this measures DRAWING, not the drag rule the tests above pin.
        view.values[7] = 1.0;
        let rect = control(&view, 7);
        let mut canvas = Canvas::new(SCREEN_WIDTH as u32, SCREEN_HEIGHT as u32);
        view.render(&mut canvas);

        // The row through the middle of the bar, and the same row resampled onto a screen.
        let row = (rect.t + 7) as u32;
        let art: Vec<u32> = (rect.l..rect.r)
            .map(|x| canvas.get(x as u32, row))
            .collect();
        let presented = |viewport: skin_ui::window::Viewport| -> Vec<u32> {
            let screen_y = (viewport.y..viewport.y + viewport.height)
                .find(|y| sampled_texel(viewport, viewport.x, *y).1 == row)
                .expect("the bar's row must be on screen");
            (viewport.x..viewport.x + viewport.width)
                .map(|x| sampled_texel(viewport, x, screen_y))
                .filter(|(tx, _)| (rect.l..rect.r).contains(&(*tx as i32)))
                .map(|(tx, ty)| canvas.get(tx, ty))
                .collect()
        };

        // 1. The art, as it lands in the Canvas: the shipped scale, which the port must not alter.
        let (art_bars, art_separators) = bars_and_separators(&art);
        assert_eq!(
            art_bars[1..art_bars.len() - 1],
            [3, 3, 3, 3, 3, 3, 4, 4, 4, 4, 4, 5, 5, 5, 5, 6, 6, 6, 7, 7, 15],
            "the shipped progress.tga, unchanged by the port"
        );
        assert_eq!(art_separators, vec![1; 22], "every separator is 1 px");

        // 2. On screen, for the default window and for two others. Every run must be exactly `k ×`
        //    its Canvas run, which is only possible while the presented scale is a whole number.
        for (surface, k) in [
            ((1600u32, 1200u32), 2usize),
            ((1280, 720), 1),
            ((3440, 1440), 2),
        ] {
            let viewport = letterbox(surface, (SCREEN_WIDTH as u32, SCREEN_HEIGHT as u32));
            assert_eq!(
                (viewport.width as usize, viewport.height as usize),
                (800 * k, 600 * k),
                "{surface:?} must present at ×{k}"
            );
            let screen = presented(viewport);
            let (bars, separators) = bars_and_separators(&screen);
            assert_eq!(
                bars[1..bars.len() - 1],
                [3, 3, 3, 3, 3, 3, 4, 4, 4, 4, 4, 5, 5, 5, 5, 6, 6, 6, 7, 7, 15]
                    .map(|width| width * k),
                "{surface:?}: on screen every bar is exactly ×{k} of the art"
            );
            assert_eq!(
                separators,
                vec![k; 22],
                "{surface:?}: and so is every separator"
            );
            // The strongest form of the same statement: the screen row IS the art row with each
            // pixel repeated `k` times -- no column duplicated more often than its neighbour.
            let repeated: Vec<u32> = art
                .iter()
                .flat_map(|p| std::iter::repeat_n(*p, k))
                .collect();
            assert_eq!(screen, repeated, "{surface:?}");
        }

        // 3. The counter-measurement that names the defect. At the ×1.2 viewport the 1280×720
        //    default used to produce, six bars that are 3 px each in the art come out `3,3,4,4,4,3`
        //    and their 1 px separators come out `1,2,1,1,1,1` -- exactly what the owner photographed.
        let stretched = skin_ui::window::Viewport::with_logical(160, 0, 960, 720, (800, 600));
        let (bars, separators) = bars_and_separators(&presented(stretched));
        assert_eq!(
            bars[1..bars.len() - 1],
            [3, 3, 4, 4, 4, 3, 4, 4, 4, 4, 4, 6, 6, 6, 6, 8, 7, 7, 8, 9, 18],
            "the ×1.2 row, digit for digit as the measurement recorded it"
        );
        assert_eq!(
            separators,
            vec![1, 2, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 1, 1, 1, 1, 1, 1, 2, 1, 1, 1]
        );
        assert_ne!(
            separators,
            vec![1; 22],
            "a fractional scale cannot keep the separators equal -- that is the whole defect"
        );
    }

    /// The other half of the whole-scale snap: it moves where every button IS on screen, so the
    /// physical→Canvas mapping has to move with it or the dialog stops taking clicks. This drives
    /// the real chain — `letterbox` → `surface_to_logical` → the dialog's own hit test — from
    /// PHYSICAL window pixels, at ×1 (offset by black bars) and at ×2 (no bars, two screen pixels
    /// per Canvas pixel).
    ///
    /// ⛔ It also moves the mouse a physical pixel BETWEEN press and release. A click test that does
    /// not is blind: `Hotspot::on_mouse` recomputes state from `(inside, down)`, and a move reported
    /// as "button up" silently drops the press — which is how 1876 green tests missed that no button
    /// in the live game worked at all.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn a_click_in_window_pixels_still_lands_on_ok_at_both_whole_scales() {
        use skin_ui::window::{letterbox, surface_to_logical};

        let _scratch = ScratchConfigDir::new("letterbox-hit");
        let mut config = SystemConfig::default();
        let Some(view) = open_mode(OptionsMode::Options, &config) else {
            return;
        };
        let (cx, cy) = centre(button(&view, "ok"));

        for (surface, k) in [((1280u32, 720u32), 1i32), ((1600, 1200), 2)] {
            let viewport = letterbox(surface, (SCREEN_WIDTH as u32, SCREEN_HEIGHT as u32));
            let mut view = open_mode(OptionsMode::Options, &config).expect("mounted above");
            // Where `ok`'s centre physically is, black bars included.
            let physical = (
                f64::from(viewport.x) + f64::from(cx * k) + 0.5,
                f64::from(viewport.y) + f64::from(cy * k) + 0.5,
            );
            let (x, y) = surface_to_logical(viewport, physical).expect("inside the canvas");
            assert_eq!(
                (x, y),
                (cx, cy),
                "{surface:?}: ×{k} maps back to `ok`'s centre"
            );

            view.on_mouse_move(x, y, false, &config);
            assert_eq!(
                view.on_mouse_down(x, y, &mut config),
                OptionsOutcome::Redraw,
                "{surface:?}: the press reached `ok` and asked for a repaint"
            );
            // The jitter: one PHYSICAL pixel right, mapped through the same viewport, button held.
            let (jx, jy) = surface_to_logical(viewport, (physical.0 + 1.0, physical.1))
                .expect("one pixel over is still inside `ok`");
            view.on_mouse_move(jx, jy, true, &config);
            view.set_value(0, 0.0, &config);
            assert_eq!(
                view.on_mouse_up(jx, jy, &mut config),
                OptionsOutcome::Close,
                "{surface:?}: the press must survive the jitter and fire `ok`"
            );
            assert_eq!(config.get_str("game.marks_on_walls"), Some("0"));
            config = SystemConfig::default();

            // ...and a point in the black bar must not reach the dialog at all.
            if viewport.x > 0 {
                assert_eq!(surface_to_logical(viewport, (0.0, physical.1)), None);
            }
            if viewport.y > 0 {
                assert_eq!(surface_to_logical(viewport, (physical.0, 0.0)), None);
            }
        }
    }

    // -- The three modes' starting panels ---------------------------------------------------------

    /// Modes 1 and 2 are expressible even though their panels are not drawn: the start panel and
    /// the button set are both what `sub_4807E0` says.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn every_options_mode_starts_on_the_panel_the_original_selects() {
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
