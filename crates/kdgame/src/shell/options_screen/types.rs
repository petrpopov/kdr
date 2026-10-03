//! Типы экрана настроек: режим, панели, исход, представления панели, кнопок и элементов.

use super::*;

/// Логический холст, в который компонуется каждый экран меню (`sub_46BCE0` фиксирует 800×600).
pub(super) const SCREEN_WIDTH: i32 = 800;

pub(super) const SCREEN_HEIGHT: i32 = 600;

/// `OptionsScreen+156` — трёхзначный режим, который пишет `sub_4807E0` (recon-ingame-menu §3.2). Режим запекается в ЭКЗЕМПЛЯР — у каждого `OptionsScreen` с рождения свой набор кнопок, — а не проверяется при клике.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptionsMode {
    /// `0` — экран настроек главного меню: `ok`/`cancel` и вкладки, старт на `Video`.
    Options,
    /// `1` — внутриигровое меню (клавиша `M`): `back`/`exit`/`save`/`load` и вкладки, старт на `TipOfTheDay`.
    InGame,
    /// `2` — экран «загрузи или уходи»: только `ok`/`cancel`, вкладки скрыты, старт на `SaveLoad`.
    LoadOnly,
}

/// `OptionsScreen+164` — видимая дочерняя панель: четыре вкладки схемы полей §3.1 плюс две, которых порт не рисует.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Video,
    Audio,
    System,
    Camera,
    /// `+100`, `sub_47D6D0`. Рисует только [`OptionsScreenView::render_ui`]: из двух хостов текстовая машинерия есть лишь у него, CPU-путь [`OptionsScreenView::render`] оставляет её пустой.
    Tip,
    /// `+104`, `sub_47D1A0` — список слотов сохранения. РИСУЕТСЯ на обоих путях: список слотов главного меню — CPU-хост, и подписи там должны читаться ([`SaveLoadPanel`]).
    SaveLoad,
}

impl Panel {
    /// Вкладка настроек, которой является эта панель, или `None` у двух панелей без настроек.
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

/// Чего просит событие ввода от вызывающего дальше.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OptionsOutcome {
    /// На экране ничего не изменилось.
    Idle,
    /// Что-то сдвинулось — перерисовать.
    Redraw,
    /// Диалог закончен — ≙ `controller->slot1()`, что у экземпляра главного меню — безусловное «назад на `MainMenu`» `sub_479E10`.
    Close,
    /// Нажата `exit` (только режим 1): хост обязан задать `mm_exitfromgame` и при «да» снести уровень. ≙ ветка `+116` `sub_47EFE0`, зовущая `sub_47A9C0` до записи `OptionsScreen+160 = 1`; вопрос здесь — отдельный объект, потому что блокировать не может ([`crate::shell::question_box`]).
    ConfirmExit,
    /// `ok` в режиме 2 — «загрузить выбранный сейв» (`recon-ingame-menu` §4: панель `SaveLoad`, `ok` грузит). Что значит «грузить», решает хозяин диалога: в оригинале это механизм сейвов, у порта его нет, поэтому хост уводит в главное меню — то же «снос уровня», что у `Esc`. Настройки НЕ применяются и файл конфигурации не пишется: на панели режима 2 настроек нет. Вышел из употребления: `ok` панели `SaveLoad` теперь несёт ВЫБРАННЫЙ СЛОТ ([`OptionsOutcome::LoadSlot`]), а не голый факт «грузи».
    #[allow(dead_code)]
    Load,
    /// Кнопка `save`/`load` (≙ `SaveLoad::setStrategy(1)`/`(2)`, `sub_4809B0`) открыла панель `SaveLoad`. Хост обязан перечитать строки слотов ([`OptionsScreenView::refresh_save_slots`]): файлы могли измениться; иначе это тот же [`OptionsOutcome::Redraw`].
    SaveLoadOpened,
    /// `ok` на панели `SaveLoad` в стратегии ЗАПИСИ — записать сейв в выбранный слот. Занятый слот хост сперва спрашивает (`mm_resaving`, `sub_47DC30` → `sub_47A9C0`); отказ по гейту «мир осел» — его дело.
    SaveSlot(SaveSlot),
    /// `ok` на панели `SaveLoad` в стратегии ЗАГРУЗКИ — загрузить выбранный слот (снос уровня и пересборка — дело хоста, `OptionsScreen+160 = 2`). Файл хост читает сам: отказ класса `Wrong save version` остаётся сообщением на панели.
    LoadSlot(SaveSlot),
}

/// Строковый ресурс, который `sub_47EFE0` кладёт в подтверждение перед уходом с уровня: «Завершить игру и выйти в главное меню?» (`Scripts/Logic/str_res.txt`, секция `MenuMgr.cpp`).
pub const EXIT_QUESTION_KEY: &str = "mm_exitfromgame";

/// Таблица вкладок, из которой строится каждая [`Tab`] — имена, которые `sub_47CCC0` кладёт (`off_6F2C6C..0x6F2C78`).
pub(super) const TAB_TABLES: [(Tab, &str); 4] = [
    (Tab::Video, "Video"),
    (Tab::Audio, "Audio"),
    (Tab::System, "System"),
    (Tab::Camera, "Camera"),
];

/// Имена десяти кнопок `OptionsScreen.txt` в порядке таблицы.
pub(super) const BUTTON_NAMES: [&str; 10] = [
    "video", "audio", "system", "camera", "ok", "cancel", "back", "exit", "save", "load",
];

/// Какая из десяти кнопок на экране сейчас. `sub_4807E0` (`OptionsScreen::setMode`) задаёт состояние, в котором диалог ОТКРЫВАЕТСЯ, и это порт читает прямо с дизассемблера (recon-ingame-menu §3.2):
///
/// | mode | `exit` `back` `save` `load` | `ok` `cancel` | tabs | opening panel |
/// |---|---|---|---|---|
/// | 0 | hidden | **visible** | visible | `Video` |
/// | 1 | **visible** | hidden | visible | `TipOfTheDay` |
/// | 2 | hidden | **visible** | **hidden** | `SaveLoad` |
///
/// Но `setMode` — не вся история, и принять её за всю было настоящим дефектом. Замер на работающем оригинале (скриншоты владельца, 2026-08-15): внутриигровой диалог открывается на странице подсказки с `НАЗАД`/`ВЫХОД`, как в таблице, — а стоит кликнуть любую из четырёх вкладок, те же два прямоугольника становятся `ОК`/`ОТМЕНА`; `ok` там применяет и возвращает на страницу подсказки — то самое поведение режима 1, которое `recon-ingame-menu` §5.3 описывал для кнопки, названной в его же §3.2 недостижимой. Пару выбирает ПАНЕЛЬ, а не режим; порт ключует пару по `panel`. Механизм в бинаре НЕ найден: четыре ветки вкладок `sub_47EFE0` лишь прячут старую панель и показывают новую (слот 68 по `+84..+96`) и кнопок не трогают; что заново показывает `ok`/`cancel`, лежит в другом месте, а до находки функция написана по ЗАМЕРУ, а не по коду.
///
/// Цена дефекта: изменение настроек во внутриигровом меню нельзя было применить вовсе — единственная достижимая левая нижняя кнопка — `back`, а она только `controller->slot1()`. Чекбоксы скрытого хода — единственная группа настроек, интересная лишь посреди уровня, их и нельзя было изменить.
#[must_use]
pub(super) fn button_visible(mode: OptionsMode, panel: Panel, name: &str) -> bool {
    match name {
        // В режиме 1 эта пара зависит от ПАНЕЛИ, а не только от режима (док функции): на странице подсказки два прямоугольника занимают `back`/`exit`, при поднятой вкладке настроек — `ok`/`cancel`; и на панели `SaveLoad` — ей нужен свой «подтвердить/отменить» [ВЫВ ПОРТА: как режим 2 «загрузись или уходи», чья панель — та же `SaveLoad` с `ok`/`cancel`].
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

/// Страница одной вкладки: своя подложка в углу своего листа.
pub(super) struct PanelView {
    pub(super) tab: Tab,
    pub(super) background: Option<Canvas>,
    /// Логический путь подложки — для GPU-пути ([`OptionsScreenView::render_ui`]).
    pub(super) background_logical: String,
    /// Экранные координаты левого верхнего угла страницы (угол её листа плюс сдвиг диалога).
    pub(super) origin: (i32, i32),
}

/// Арт, которым рисуется контрол.
pub(super) enum ControlArt {
    /// `static` с `static_states = 2`: картинка на состояние, и слот состояния 0 ПУСТ во всех пятнадцати шипнутых строках — невыбранный флажок не рисует ничего, и сквозь него видна подложка страницы.
    Check { states: Vec<Option<Canvas>> },
    /// `progress.tga`, 131×15, рисуется обрезанным до левых `trunc(width * value)` колонок. Два утверждения, считано с бинаря лишь одно:
    ///
    /// - [ДИЗ] число колонок — УСЕЧЕНИЕ, не округление: `0x4BDA1E mulss xmm0,[edi+0x40]; cvttss2si`. Закреплено точными пикселями ([`the_slider_fill_truncates_the_column_count_it_never_rounds_it`][test]) на обоих путях рисования;
    /// - [ВЫВ, трактовка порта] это число — ШИРИНА ЗАЛИВКИ (картинка — вся полоса и обрезается), а не положение рисуемой в нём рукоятки. Recon называет значение `knob_px`, «позиция бегунка» (`recon-options-tabs-widgets.md`, строки 166 и 494), и не читал, что виджет с ним делает. ДАННЫЕ склоняют к такому чтению (картинка 131 px при регионе 130 px — как рукоять была бы размером с собственную дорожку), поэтому порт рисует так, но «вся полоса, не рукоять» — чтение арта портом, а не дизассемблированное.
    ///
    /// [test]: tests::the_slider_fill_truncates_the_column_count_it_never_rounds_it
    Slider { bar: Option<Canvas> },
}

/// Один из 25 виджетов настроек, разрешённый в экранный прямоугольник.
pub(super) struct ControlView {
    /// Индекс в [`SETTINGS`] — и в массив записей `OptionsWrapper`.
    pub(super) rec: usize,
    pub(super) rect: Rect,
    pub(super) art: ControlArt,
    /// Тот же арт по логическому пути: запись на состояние у флажка и ровно одна у ползунка; пустая строка — «это состояние ничего не рисует», шипнутое состояние 0.
    pub(super) logicals: Vec<String>,
}

pub(super) struct ButtonView {
    pub(super) name: &'static str,
    pub(super) hotspot: Hotspot<()>,
    /// Три картинки по логическому пути в порядке КОЛОНОК (normal, selected, pushed).
    pub(super) logicals: [String; 3],
    /// Слоты звука кнопки ≙ `WidgetSoundMgr` кнопки-виджета (лист несёт только `button_sound_pushed`: hover/release у шипнутых опций молчат — это данные).
    pub(super) sounds: WidgetSounds,
}

/// Диалог настроек: состояние, арт и hit-test. Самодостаточен — окна не касается, и каждая изменяющая точка входа берёт реестр настроек простым `&mut` аргументом.
pub struct OptionsScreenView {
    pub(super) mode: OptionsMode,
    /// Где левый верхний угол листа на холсте ≙ центрирование `sub_45CAF0`.
    pub(super) offset: (i32, i32),
    /// Собственный размер листа (`471×420`) — чтобы [`Self::layout`] мог пере-центрировать.
    pub(super) sheet: (i32, i32),
    pub(super) frame: Option<Canvas>,
    /// Логический путь рамки ([`Self::render_ui`]).
    pub(super) frame_logical: String,
    /// `TipOfTheDay.txt` с единственным виджетом `tip`, уже несущим выбранную подсказку. `None`, когда нет листа или `Tips.txt`; отсутствующая панель ничего не рисует, заглушки нет.
    pub(super) tip: Option<crate::logic::interface::Screen>,
    pub(super) panels: Vec<PanelView>,
    pub(super) buttons: Vec<ButtonView>,
    pub(super) controls: Vec<ControlView>,
    /// РИСУЕМЫЕ позиции в единицах ползунка, по одной на запись. Заполняется из реестра при открытии и заново `cancel`; рендер читает это, а не конфиг, поэтому ещё не применённая правка видна на экране.
    pub(super) values: [f32; 25],
    pub(super) wrapper: OptionsWrapper,
    pub(super) active: Panel,
    /// Индекс в [`Self::controls`] ползунка, который тянет мышь.
    pub(super) dragging: Option<usize>,
    /// Панель сейвов — стратегия, строки, выбор, отказ.
    pub(super) save_load: SaveLoadPanel,
    /// Угол листа `SaveLoad.txt` (53,77,415,365) на экране — из него рисуется подложка.
    pub(super) save_load_origin: (i32, i32),
    /// Подложка панели `SaveLoad.txt` (`save.tga`) — логический путь (обе дороги рисования идут через [`UiBuilder`], канвасы не нужны).
    pub(super) save_load_backdrop_logical: String,
    /// Маркер выбора (`selection.tga`) — логический путь.
    pub(super) save_load_selection_logical: String,
    /// Ресурсы для CPU-хоста (MenuScene): тот же [`UiBuilder`], кадр панели блитится в холст.
    pub(super) save_load_resources: UiResources,
    /// Гарнитура и цвет подписей строк — `edit_font`/`edit_color` из `SaveLoad.txt`.
    pub(super) save_load_face: String,
    pub(super) save_load_color: [f32; 4],
    /// ≙ `WidgetSoundMgr::Player`: звуки кнопок диалога (лист называет по блоку на кнопку — `options_button_ok` и т.п.).
    pub(super) widget_sounds: WidgetSoundPlayer,
}
