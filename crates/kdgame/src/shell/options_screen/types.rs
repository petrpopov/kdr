//! Типы экрана настроек: режим, панели, исход, представления панели, кнопок и элементов.

use super::*;

/// The logical canvas every menu screen is composed into (`sub_46BCE0` pins 800×600).
pub(super) const SCREEN_WIDTH: i32 = 800;

pub(super) const SCREEN_HEIGHT: i32 = 600;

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

impl Panel {
    /// The settings tab this panel is, or `None` for the two panels that carry no settings.
    #[must_use]
    pub(super) fn tab(self) -> Option<Tab> {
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
pub(super) const TAB_TABLES: [(Tab, &str); 4] = [
    (Tab::Video, "Video"),
    (Tab::Audio, "Audio"),
    (Tab::System, "System"),
    (Tab::Camera, "Camera"),
];

/// The names of the ten buttons of `OptionsScreen.txt`, in table order.
pub(super) const BUTTON_NAMES: [&str; 10] = [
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
pub(super) fn button_visible(mode: OptionsMode, panel: Panel, name: &str) -> bool {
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
pub(super) struct PanelView {
    pub(super) tab: Tab,
    pub(super) background: Option<Canvas>,
    /// The backdrop's logical path, for the GPU path — see [`OptionsScreenView::render_ui`].
    pub(super) background_logical: String,
    /// Screen coordinates of the page's top-left corner (its sheet corner plus the dialog offset).
    pub(super) origin: (i32, i32),
}

/// The art a control draws with.
pub(super) enum ControlArt {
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
pub(super) struct ControlView {
    /// Index into [`SETTINGS`] — and into `OptionsWrapper`'s record array.
    pub(super) rec: usize,
    pub(super) rect: Rect,
    pub(super) art: ControlArt,
    /// The same art by logical path, one entry per state for a checkbox and exactly one for a
    /// slider. An empty string means "this state draws nothing", which is the shipped state 0.
    pub(super) logicals: Vec<String>,
}

pub(super) struct ButtonView {
    pub(super) name: &'static str,
    pub(super) hotspot: Hotspot<()>,
    /// The three pictures by logical path, in COLUMN order (normal, selected, pushed).
    pub(super) logicals: [String; 3],
    /// W2: слоты звука этой кнопки ≙ `WidgetSoundMgr` у кнопки-виджета (лист несёт только
    /// `button_sound_pushed` — hover/release у шипнутых опций молчат, и это данные).
    pub(super) sounds: WidgetSounds,
}

/// The settings dialog: state, art and hit testing. Self-contained — it never touches a window, and
/// every mutating entry point takes the settings registry as a plain `&mut` argument.
pub struct OptionsScreenView {
    pub(super) mode: OptionsMode,
    /// Where the sheet's top-left corner sits in the canvas, ≙ `sub_45CAF0`'s centring.
    pub(super) offset: (i32, i32),
    /// The sheet's own size (`471×420`), kept so [`Self::layout`] can re-centre it.
    pub(super) sheet: (i32, i32),
    pub(super) frame: Option<Canvas>,
    /// The frame's logical path — see [`Self::render_ui`].
    pub(super) frame_logical: String,
    /// `TipOfTheDay.txt` with its single `tip` widget already carrying the chosen hint. `None` when
    /// either the sheet or `Tips.txt` is missing; a missing panel draws nothing, and no placeholder.
    pub(super) tip: Option<crate::logic::interface::Screen>,
    pub(super) panels: Vec<PanelView>,
    pub(super) buttons: Vec<ButtonView>,
    pub(super) controls: Vec<ControlView>,
    /// The DRAWN positions, in slider units, one per record. Filled from the registry on open
    /// and re-filled by `cancel`; the renderer reads this and never the config, so an edit that has
    /// not been applied yet is still visible on screen.
    pub(super) values: [f32; 25],
    pub(super) wrapper: OptionsWrapper,
    pub(super) active: Panel,
    /// Index into [`Self::controls`] of the slider the mouse is dragging.
    pub(super) dragging: Option<usize>,
    /// Панель сейвов — стратегия, строки, выбор, отказ.
    pub(super) save_load: SaveLoadPanel,
    /// Угол листа `SaveLoad.txt` (53,77,415,365) на экране — подложка рисуется из него.
    pub(super) save_load_origin: (i32, i32),
    /// Подложка панели `SaveLoad.txt` (`save.tga`) — логический путь (обе дороги рисования
    /// идут через [`UiBuilder`], канвасы не нужны).
    pub(super) save_load_backdrop_logical: String,
    /// Маркер выбора (`selection.tga`) — логический путь.
    pub(super) save_load_selection_logical: String,
    /// Ресурсы для CPU-хоста (MenuScene): тот же [`UiBuilder`] кадр панели блютится в холст.
    pub(super) save_load_resources: UiResources,
    /// Гарнитура и цвет подписей строк — `edit_font`/`edit_color` из `SaveLoad.txt`.
    pub(super) save_load_face: String,
    pub(super) save_load_color: [f32; 4],
    /// W2 ≙ `WidgetSoundMgr::Player`: звуки кнопок этого диалога (лист называет по одному
    /// блоку на кнопку — `options_button_ok` и т.п.).
    pub(super) widget_sounds: WidgetSoundPlayer,
}
