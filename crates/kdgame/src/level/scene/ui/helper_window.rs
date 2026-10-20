//! Интерфейс: окно «Помощника» (`HelperScreen`), F1 и кадр менеджера. Автоматы — [`crate::logic::helper`]; разведка — `docs/spec-b3a-helper.md`. Окно бывает только у КДР 1.8 ([`crate::logic::helper::engine_has_helper`]): у `kdgame.exe` помощников никто не строит, и этот модуль там молчит.
//!
//! `{ПСК sub_4BA410}` (у `kdgame` — та же `sub_45F060`) окно строится так: `content` получает текст строки `helper.txt`; `image_place` — рамка, в которой по центру стоит картинка `Pictures/Interface/HelperScreen/Images/<image>.tga` (`sub_4BBD60`, размер — `GetSurfaceDesc`); `show_this_message_text` и `show_helper_text` — строки `str_res.txt` `dsh_show_this_message`/`dsh_show_helper`; состояния двух статиков-галок — байты `a2[48]`/`a2[49]` записи ([`WindowChecks`]).
//! `{ПСК sub_4BA970}` показ — вложенный модальный цикл: ПЕРЕД ним каждый ребёнок родителя (`GameScreen`), кроме самого `HelperScreen`, запоминает свою видимость и прячется (`vt+104`/`vt+100(0)`), после цикла видимость возвращается. Значит, под окном нет ни HUD, ни открытого экрана (торговли, журнала…), ни иконок врагов — только мир; мир при этом стоит (кадр уровня внутри вложенного цикла не идёт).
//! `{ПСК sub_4BA330}` тик окна: закрывают четыре клавиши — `Esc`, `Enter`, `Пробел`, `NumEnter` (`byte_6CAB51`/`6CAB6C`/`6CAB89`/`6CABEC` = массив `0x6CAB50` + DIK; тот же массив, где менеджер читает F1 `0x6CAB8B`); колесо над `content` или над пустым местом листает `content` (`vt+236`). Кнопка `ok` — статик на три картинки, закрывает по отпусканию. `{ВЫВ}` Массив `0x6CAB50` — отпускания: у `kdgame` тот же тик окна (`sub_45F8C0`) читает `0x70DB88` + DIK, а это массив отпусканий (окно сейвов, `docs`); клавиши закрывают окно и F1 зовёт подсказку по ОТПУСКАНИЮ.
//! Место окна — метка 5 (`center`) родителя `GameScreen` (`sub_461C70`: `sub_45CDC0(this, helper, 5)`), то есть по центру холста.

use crate::level::scene::*;
use crate::logic::helper::{MenuForm, Show, WindowChecks};
use crate::logic::text_scroll::{self, Arrow, ScrollMode};

/// Основа имени листа.
const SCREEN: &str = "HelperScreen";

/// `{ДИЗ 0x6514E4}` каталог картинок строки таблицы.
const IMAGES_DIR: &str = "Pictures/Interface/HelperScreen/Images/";

/// Имена виджетов окна (`sub_4BA010`).
const OK: &str = "ok";
const THIS_MESSAGE: &str = "show_this_message";
const HELPER: &str = "show_helper";
const CONTENT: &str = "content";

/// Форма оригинала, в которой стоит игра: с кодом события 11 или без него.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::level::scene) enum HelperForm {
    /// Форма, вход в которую рассылает событие 11 с кодом.
    Coded(MenuForm),
    /// Форма без события (паника): уход в неё рассылки не делает, возврат из неё — вход в игровую форму.
    Silent,
}

impl GameScene {
    /// Форма, которой соответствует состояние экранов; `None` — окно ВНУТРИ текущей формы (реплика, описание, сведения о герое), форма не меняется.
    fn helper_form_of(state: crate::logic::screens::GameScreenState) -> Option<HelperForm> {
        use crate::logic::screens::GameScreenState;
        match state {
            GameScreenState::None => Some(HelperForm::Coded(MenuForm::Game)),
            GameScreenState::Trade => Some(HelperForm::Coded(MenuForm::Trade)),
            GameScreenState::Journal => Some(HelperForm::Coded(MenuForm::Journal)),
            GameScreenState::Inventory => Some(HelperForm::Coded(MenuForm::Inventory)),
            GameScreenState::HiddenMovement => Some(HelperForm::Coded(MenuForm::HiddenMovement)),
            GameScreenState::Panic => Some(HelperForm::Silent),
            GameScreenState::Dialog
            | GameScreenState::HeroInfo
            | GameScreenState::Helper
            | GameScreenState::Options
            | GameScreenState::Description => None,
        }
    }

    /// ≙ `sub_50B130`, один кадр менеджера: `F1` — аргумент тика; пора показаться — в очередь, из очереди — по одному.
    pub(in crate::level::scene) fn helper_frame(&mut self) {
        crate::logic::helper::ensure(&self.level.assets);
        // Вход в форму ≙ событие 11 (`sub_5420A0`…`sub_5424E0`: каждая форма на входе шлёт свой код). Порт ловит смену формы между кадрами, а не в каждом месте, где экран открывается; первый кадр уровня — вход в игровую форму.
        if let Some(form) = Self::helper_form_of(self.ui.screens.current()) {
            if self.helper_ui.form != Some(form) {
                self.helper_ui.form = Some(form);
                if let HelperForm::Coded(code) = form {
                    crate::logic::helper::event(&crate::logic::helper::HelperEvent::FormEntered(
                        code,
                    ));
                }
            }
        }
        // {ВЫВ} «новый квест»: текст `new_quest` описывает мигающую кнопку журнала («новое задание, запись базы данных или карта»); источник кода 9 в образе — `sub_57E270`, вызывающих у него нет. Порт берёт фронт «в журнале появилось непрочитанное» — тот же предикат, что мигание значка.
        let unread = self.journal_unread_sections().contains(&true);
        if self.helper_ui.unread_before == Some(false) && unread {
            crate::logic::helper::event(&crate::logic::helper::HelperEvent::NewQuest);
        }
        self.helper_ui.unread_before = Some(unread);
        // `FirstEnemyHelper`: отношения «война» (боевой режим) и замеченный враг (сумма опасности видимых живых врагов > 0).
        crate::logic::helper::event(&crate::logic::helper::HelperEvent::HostileMode(
            self.world.combat.current,
        ));
        if self.sighting.seen_danger.live > 0 {
            crate::logic::helper::event(&crate::logic::helper::HelperEvent::EnemySpotted);
        }
        let f1 = std::mem::take(&mut self.helper_ui.f1);
        let shows = crate::logic::helper::tick(f1 && self.helper_ui.window.is_none());
        self.helper_ui.queue.extend(shows);
        // Реплика и подсказка не накладываются: ждём закрытия окна реплики.
        if self.helper_ui.window.is_none() && self.say.window.is_none() {
            if let Some(show) = self.helper_ui.queue.pop_front() {
                self.open_helper_window(show);
            }
        }
    }

    /// ≙ `sub_509150` + `sub_5434F0`: гейт `game.helper`, сброс флагов первого показа и окно.
    pub(in crate::level::scene) fn open_helper_window(&mut self, show: Show) {
        if !crate::logic::helper::enabled() {
            return;
        }
        let Some((row, checks)) = crate::logic::helper::begin_show(show) else {
            eprintln!(
                "kdrport helper: строки {} в helper.txt нет — подсказка не показана",
                show.row
            );
            return;
        };
        let path = self.level.assets.screen_file(SCREEN);
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("kdrport interface: no {SCREEN}.txt ({})", path.display());
            crate::logic::helper::finish_show(show, checks);
            return;
        };
        let Ok(mut screen) = crate::logic::interface::Screen::parse("HelperScreen.txt", &bytes)
        else {
            eprintln!("kdrport interface: {SCREEN}.txt не парсится");
            crate::logic::helper::finish_show(show, checks);
            return;
        };
        screen.resolve_tips(&self.level.strings);
        set_widget_text(&mut screen, "content", row.message.clone());
        set_widget_text(
            &mut screen,
            "show_this_message_text",
            self.level.strings.get("dsh_show_this_message").to_owned(),
        );
        set_widget_text(
            &mut screen,
            "show_helper_text",
            self.level.strings.get("dsh_show_helper").to_owned(),
        );
        Self::apply_helper_checks(&mut screen, checks);
        let assets = crate::level::ui::screen_assets(&screen);
        for face in assets.fonts {
            self.ensure_font(&face);
        }
        for picture in assets.pictures {
            self.ensure_picture(&picture);
        }
        let image = (!row.image.is_empty()).then(|| format!("{}{}.tga", IMAGES_DIR, row.image));
        if let Some(image) = &image {
            self.ensure_picture(image);
        }
        eprintln!(
            "kdrport level {}: помощник {} (строка {}) показан",
            self.level.name,
            crate::logic::helper::NAMES[show.idx],
            show.row
        );
        self.helper_ui.window = Some(HelperWindow {
            screen,
            offset: (0, 0),
            image,
            show,
            checks,
        });
        self.helper_ui.pressed_widget = None;
        self.helper_ui.wheel_carry = 0.0;
        // Зажатые до окна клавиши камеры не едут под окном: вложенный цикл оригинала кадр уровня не крутит, а порт строит массив зажатых клавиш из событий, которые окно глотает (как у внутриигрового меню).
        self.input.pressed.clear();
        let name = crate::logic::helper::NAMES[show.idx];
        self.note_trace(
            "helper_show",
            None,
            None,
            format!("name={name} row={}", show.row),
        );
        let (width, height) = self.ui_canvas_i32();
        self.layout_helper_window(width, height);
    }

    /// Состояния статиков-галок: картинка 1 — «стоит» (`check_s`), 0 — «не стоит» (`check_n`).
    fn apply_helper_checks(screen: &mut crate::logic::interface::Screen, checks: WindowChecks) {
        for (name, on) in [(THIS_MESSAGE, checks.this_message), (HELPER, checks.helper)] {
            if let Some(widget) = screen.widget_mut(name) {
                crate::logic::screens::set_static_state(widget, usize::from(on));
            }
        }
    }

    /// Окно по центру холста (раз в кадр: размер холста мог смениться).
    pub(in crate::level::scene) fn layout_helper_window(&mut self, width: i32, height: i32) {
        if let Some(window) = self.helper_ui.window.as_mut() {
            let (left, top, right, bottom) = window.screen.sheet.bounds();
            window.offset = (
                (width - (right - left)) / 2 - left,
                (height - (bottom - top)) / 2 - top,
            );
        }
    }

    /// Закрыть окно: галки возвращаются в состояние помощников (`0x50928A..0x5092A1`).
    pub(in crate::level::scene) fn close_helper_window(&mut self) {
        if let Some(window) = self.helper_ui.window.take() {
            crate::logic::helper::finish_show(window.show, window.checks);
            self.note_trace(
                "helper_close",
                None,
                None,
                format!(
                    "name={} this_message={} helper={}",
                    crate::logic::helper::NAMES[window.show.idx],
                    window.checks.this_message,
                    window.checks.helper
                ),
            );
            eprintln!(
                "kdrport level {}: помощник {} закрыт (это сообщение: {}, помощник: {})",
                self.level.name,
                crate::logic::helper::NAMES[window.show.idx],
                window.checks.this_message,
                window.checks.helper
            );
        }
        self.helper_ui.pressed_widget = None;
    }

    /// Ввод модального окна (`sub_4BA330` и обработчик кликов листа): четыре клавиши закрывают по отпусканию, `ok` и галки действуют отпусканием над тем же виджетом, колесо и стрелки листают `content`; всё остальное съедено.
    pub(in crate::level::scene) fn pump_helper_window(
        &mut self,
        event: &UiEvent,
    ) -> Option<SceneCmd> {
        use winit::keyboard::KeyCode;
        match event {
            UiEvent::Key {
                code: KeyCode::Escape | KeyCode::Enter | KeyCode::Space | KeyCode::NumpadEnter,
                state: UiElementState::Released,
                ..
            } => {
                self.close_helper_window();
                Some(SceneCmd::Redraw)
            }
            UiEvent::Key { .. } => Some(SceneCmd::Continue),
            UiEvent::Wheel(delta) => {
                let notches = match delta {
                    UiWheelDelta::Lines(_, y) => *y,
                    UiWheelDelta::Pixels(_, y) => {
                        crate::logic::text_scroll::wheel_pixels_to_notches(*y)
                    }
                };
                self.wheel_helper_content(notches);
                Some(SceneCmd::Redraw)
            }
            UiEvent::MouseButton {
                button: UiMouseButton::Left,
                state,
            } => {
                let cursor = self.input.cursor_screen?;
                let window = self.helper_ui.window.as_ref()?;
                let (x, y) = (cursor.0 as i32, cursor.1 as i32);
                let (local_x, local_y) = (x - window.offset.0, y - window.offset.1);
                let hit = window
                    .screen
                    .hit_test(local_x, local_y)
                    .map(|widget| widget.name.clone());
                if *state == UiElementState::Pressed {
                    // Стрелки `content` (`textbox_scrollrequire = 1`): шаг строки на нажатие (`sub_487920` → слот 55).
                    if hit.as_deref() == Some(CONTENT) {
                        if let Some(arrow) = self.helper_arrow_at(local_x, local_y) {
                            self.scroll_helper_content(ScrollOpHelper::Mode(arrow.mode()));
                        }
                    }
                    self.helper_ui.pressed_widget = hit;
                    return Some(SceneCmd::Redraw);
                }
                let pressed = self.helper_ui.pressed_widget.take();
                if hit.is_some() && hit == pressed {
                    match hit.as_deref() {
                        Some(OK) => self.close_helper_window(),
                        Some(THIS_MESSAGE) => self.toggle_helper_check(true),
                        Some(HELPER) => self.toggle_helper_check(false),
                        _ => {}
                    }
                }
                Some(SceneCmd::Redraw)
            }
            UiEvent::MouseButton { .. } => Some(SceneCmd::Continue),
            _ => None,
        }
    }

    /// Стрелка `content` под точкой листа окна.
    fn helper_arrow_at(&self, x: i32, y: i32) -> Option<Arrow> {
        let window = self.helper_ui.window.as_ref()?;
        let widget = window.screen.widget(CONTENT)?;
        let crate::logic::interface::Body::TextBox(text_box) = &widget.body else {
            return None;
        };
        let scroll = text_box.scroll.as_ref()?;
        let (sheet_x, sheet_y) = window.screen.origin();
        let (left, top, right, bottom) = widget.region.bounds();
        let (width, height) = (right - left, bottom - top);
        let (left, top) = (left + sheet_x, top + sheet_y);
        [Arrow::Up, Arrow::Down].into_iter().find(|arrow| {
            let rect = text_scroll::arrow_rect(*arrow, width, height, scroll);
            x >= left + rect[0] && x < left + rect[2] && y >= top + rect[1] && y < top + rect[3]
        })
    }

    /// `{ПСК sub_4BA330}` колесо листает `content`, если курсор над ним или над пустым местом (не над другим виджетом окна); шаг — `sub_4879E0`.
    fn wheel_helper_content(&mut self, notches: f32) {
        let Some(window) = self.helper_ui.window.as_ref() else {
            return;
        };
        if let Some((x, y)) = self.input.cursor_screen {
            let under = window
                .screen
                .hit_test(x as i32 - window.offset.0, y as i32 - window.offset.1)
                .map(|widget| widget.name.clone());
            if under.is_some_and(|name| name != CONTENT) {
                return;
            }
        }
        let Some(line) = self
            .helper_content_font()
            .map(|font| font.font.line_height as i32)
        else {
            return;
        };
        let mut carry = self.helper_ui.wheel_carry;
        let pixels = text_scroll::wheel_pixels(line, notches, &mut carry);
        self.helper_ui.wheel_carry = carry;
        self.scroll_helper_content(ScrollOpHelper::Pixels(pixels));
    }

    fn helper_content_font(&mut self) -> Option<std::sync::Arc<crate::level::ui::UiFont>> {
        let face = match &self.helper_ui.window.as_ref()?.screen.widget(CONTENT)?.body {
            crate::logic::interface::Body::TextBox(text_box) => text_box.style.font.clone(),
            _ => return None,
        };
        self.ensure_font(&face);
        self.ui.resources.font(&face).cloned()
    }

    /// Сдвиг текста `content` (слоты 54/55 `TextBox`, арифметика — [`text_scroll`]).
    fn scroll_helper_content(&mut self, op: ScrollOpHelper) {
        let Some(font) = self.helper_content_font() else {
            return;
        };
        let line = font.font.line_height as i32;
        let Some(widget) = self
            .helper_ui
            .window
            .as_mut()
            .and_then(|window| window.screen.widget_mut(CONTENT))
        else {
            return;
        };
        let (region_width, region_height) = (widget.region.width(), widget.region.height());
        let crate::logic::interface::Body::TextBox(text_box) = &mut widget.body else {
            return;
        };
        let content = text_scroll::content_height(
            &font.font,
            &text_box.style.text,
            text_box.style.align,
            region_width,
            region_height,
            text_box.scroll.as_ref(),
        );
        let hidden = text_scroll::overflow(content, region_height);
        let before = text_box.scroll_offset;
        text_box.scroll_offset = match op {
            ScrollOpHelper::Mode(mode) => text_scroll::scroll_mode(before, mode, line, hidden),
            ScrollOpHelper::Pixels(delta) => text_scroll::scroll_by(before, delta, hidden),
        };
    }

    fn toggle_helper_check(&mut self, this_message: bool) {
        if let Some(window) = self.helper_ui.window.as_mut() {
            if this_message {
                window.checks.this_message = !window.checks.this_message;
            } else {
                window.checks.helper = !window.checks.helper;
            }
            Self::apply_helper_checks(&mut window.screen, window.checks);
        }
    }

    /// Наблюдаемый выход окна для тестов: имя помощника, текст `content`, картинка, обе галки.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn helper_window_view(&self) -> Option<HelperWindowView> {
        let window = self.helper_ui.window.as_ref()?;
        let content = match &window.screen.widget("content")?.body {
            crate::logic::interface::Body::TextBox(text) => text.style.text.clone(),
            _ => String::new(),
        };
        Some(HelperWindowView {
            name: crate::logic::helper::NAMES[window.show.idx],
            content,
            image: window.image.clone(),
            this_message: window.checks.this_message,
            helper: window.checks.helper,
        })
    }

    /// Шов: абсолютный прямоугольник виджета открытого окна при холсте `width × height` — место, куда его рисует кадр.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn helper_widget_rect(
        &mut self,
        widget: &str,
        width: i32,
        height: i32,
    ) -> Option<[i32; 4]> {
        self.layout_helper_window(width, height);
        let window = self.helper_ui.window.as_ref()?;
        let (left, top, right, bottom) = window.screen.widget(widget)?.region.bounds();
        Some([
            left + window.offset.0,
            top + window.offset.1,
            right + window.offset.0,
            bottom + window.offset.1,
        ])
    }

    /// Сколько окон ждёт очереди.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn helper_queue_len(&self) -> usize {
        self.helper_ui.queue.len()
    }

    /// Окно и картинка в кадр: поверх всех модальных слоёв.
    pub(in crate::level::scene) fn draw_helper_window(
        &self,
        builder: &mut crate::level::ui::UiBuilder<'_>,
        clip: crate::level::ui::Rect,
    ) {
        let Some(window) = self.helper_ui.window.as_ref() else {
            return;
        };
        builder.screen_at(&window.screen, window.offset.0, window.offset.1, clip);
        if let (Some(image), Some(widget)) = (&window.image, window.screen.widget("image_place")) {
            let (sheet_x, sheet_y) = window.screen.origin();
            let (left, top, right, bottom) = widget.region.bounds();
            builder.picture_centered(
                image,
                [
                    left + sheet_x + window.offset.0,
                    top + sheet_y + window.offset.1,
                    right + sheet_x + window.offset.0,
                    bottom + sheet_y + window.offset.1,
                ],
                clip,
            );
        }
    }
}

/// Сдвиг текста окна: шаг по режиму (стрелка) или пиксели (колесо).
#[derive(Debug, Clone, Copy)]
enum ScrollOpHelper {
    Mode(ScrollMode),
    Pixels(i32),
}

/// Что видит игрок в окне «Помощника» — для проверок на настоящей карте.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelperWindowView {
    pub name: &'static str,
    pub content: String,
    pub image: Option<String>,
    pub this_message: bool,
    pub helper: bool,
}
