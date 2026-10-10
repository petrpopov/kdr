//! Интерфейс: окно «Помощника» (`HelperScreen`), F1 и кадр менеджера. Автоматы — [`crate::logic::helper`]; разведка — `docs/spec-b3a-helper.md`.
//!
//! `{ПСК sub_4BA410}` окно строится так: `content` получает текст строки `helper.txt`; `image_place` — рамка, в которой по центру стоит картинка `Pictures/Interface/HelperScreen/Images/<image>.tga` (`sub_4BBD60`, размер — `GetSurfaceDesc`); `show_this_message_text` и `show_helper_text` — строки `str_res.txt` `dsh_show_this_message`/`dsh_show_helper`; состояния двух статиков-галок — байты `a2[48]`/`a2[49]` записи ([`WindowChecks`]).
//! `{ПСК sub_4BA330}` закрывают окно четыре клавиши (те же, что у реплики: `Esc`, `Enter`, `Пробел`, `NumEnter`) и кнопка `ok` (статик на три картинки, закрывает по отпусканию — как `ok` у описания флага).
//! `{ВЫВ}` Окно ставится по центру холста: оригинал кладёт вложенный экран одной меткой родителя (`link`), в `HelperScreen.txt` метки нет.

use crate::level::scene::*;
use crate::logic::helper::{MenuForm, Show, WindowChecks};

/// Основа имени листа.
const SCREEN: &str = "HelperScreen";

/// `{ДИЗ 0x6514E4}` каталог картинок строки таблицы.
const IMAGES_DIR: &str = "Pictures/Interface/HelperScreen/Images/";

/// Имена виджетов окна (`sub_4BA010`).
const OK: &str = "ok";
const THIS_MESSAGE: &str = "show_this_message";
const HELPER: &str = "show_helper";

impl GameScene {
    /// Какую форму меню открыл экран (`MenuHelper` слушает коды 2/4/5 события 11 — `sub_542210`, `sub_542340`, `sub_5424E0`; код 1 — внутриигровое меню).
    pub(in crate::level::scene) fn helper_form_of(
        state: crate::logic::screens::GameScreenState,
    ) -> Option<MenuForm> {
        use crate::logic::screens::GameScreenState;
        match state {
            GameScreenState::Trade => Some(MenuForm::Trade),
            GameScreenState::Journal => Some(MenuForm::Journal),
            GameScreenState::Inventory => Some(MenuForm::Inventory),
            _ => None,
        }
    }

    /// ≙ `sub_50B130`, один кадр менеджера: `F1` — аргумент тика; пора показаться — в очередь, из очереди — по одному.
    pub(in crate::level::scene) fn helper_frame(&mut self) {
        crate::logic::helper::ensure(&self.level.assets);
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
                "kdr helper: строки {} в helper.txt нет — подсказка не показана",
                show.row
            );
            return;
        };
        let path = self.level.assets.screen_file(SCREEN);
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("kdr interface: no {SCREEN}.txt ({})", path.display());
            crate::logic::helper::finish_show(show, checks);
            return;
        };
        let Ok(mut screen) = crate::logic::interface::Screen::parse("HelperScreen.txt", &bytes)
        else {
            eprintln!("kdr interface: {SCREEN}.txt не парсится");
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
            "kdr level {}: помощник {} (строка {}) показан",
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
            eprintln!(
                "kdr level {}: помощник {} закрыт (это сообщение: {}, помощник: {})",
                self.level.name,
                crate::logic::helper::NAMES[window.show.idx],
                window.checks.this_message,
                window.checks.helper
            );
        }
        self.helper_ui.pressed_widget = None;
    }

    /// Ввод модального окна: четыре клавиши и `ok` закрывают, галки переключаются отпусканием, остальное съедено.
    pub(in crate::level::scene) fn pump_helper_window(
        &mut self,
        event: &UiEvent,
    ) -> Option<SceneCmd> {
        use winit::keyboard::KeyCode;
        match event {
            UiEvent::Key {
                code,
                state: UiElementState::Pressed,
                repeat: false,
            } => match code {
                KeyCode::Escape | KeyCode::Enter | KeyCode::Space | KeyCode::NumpadEnter => {
                    self.close_helper_window();
                    Some(SceneCmd::Redraw)
                }
                _ => Some(SceneCmd::Continue),
            },
            UiEvent::Key { .. } | UiEvent::Wheel(_) => Some(SceneCmd::Continue),
            UiEvent::MouseButton {
                button: UiMouseButton::Left,
                state,
            } => {
                let cursor = self.input.cursor_screen?;
                let window = self.helper_ui.window.as_ref()?;
                let (x, y) = (cursor.0 as i32, cursor.1 as i32);
                let hit = window
                    .screen
                    .hit_test(x - window.offset.0, y - window.offset.1)
                    .map(|widget| widget.name.clone());
                if *state == UiElementState::Pressed {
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

/// Что видит игрок в окне «Помощника» — для проверок на настоящей карте.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelperWindowView {
    pub name: &'static str,
    pub content: String,
    pub image: Option<String>,
    pub this_message: bool,
    pub helper: bool,
}
