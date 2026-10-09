//! Интерфейс: прокрутка текстбоксов открытых экранов — стрелки `up`/`down`, колесо мыши.
//!
//! `{ДИЗ}` `TextBox` (vtable `0x688DF4`): колесо — слот 33 (`sub_4879E0`), стрелки — `sub_487920` (слот 12), шаг и сдвиг — слоты 54/55 (`sub_487A90`/`sub_487B60`); арифметика — [`crate::logic::text_scroll`].
//! Свои стрелки (картинки в углах рамки) — только у текстбоксов с `textbox_scrollrequire = 1`. Окно реплики (`DialogScreen`, `scrollrequire = 0`, режим `console`) листает свой `content` ИНАЧЕ: `static`-виджеты листа `up`/`down` читает обработчик событий окна `sub_45E930` ({ДИЗ}: событие 2/4 → `content->+220(0|1, 1)`, то есть тот же слот 55 `sub_487B60`, строка вверх/вниз с повтором раз в 0.09 с); колесо над `content` слот 33 (`sub_4879E0`) шлёт сдвиг БЕЗ проверки `scrollrequire`. Прежняя запись «событий `up`/`down` окно не читает» была неверной: она смотрела только `sub_45F6F0` (четыре клавиши и ЛКМ-дописывание) и пропустила `sub_45E930`.

use crate::level::scene::*;
use crate::logic::interface::Body;
use crate::logic::text_scroll::{self, Arrow, ScrollMode};

/// Прокручиваемый текстбокс открытого экрана: где он стоит на холсте и как зовётся.
#[derive(Debug, Clone)]
pub(in crate::level::scene) struct ScrollableBox {
    /// Лист-владелец (для вложенных листов журнала — имя листа, не окна).
    pub(in crate::level::scene) screen: String,
    pub(in crate::level::scene) widget: String,
    /// `[left, top, right, bottom]` в пикселях холста.
    pub(in crate::level::scene) rect: [i32; 4],
}

/// Что сделать со сдвигом текста.
#[derive(Debug, Clone, Copy)]
pub(in crate::level::scene) enum ScrollOp {
    /// Слот 55: шаг по режиму.
    Mode(ScrollMode),
    /// Слот 54: сдвиг на N пикселей (`> 0` — к началу).
    Pixels(i32),
}

impl GameScene {
    /// Все прокручиваемые текстбоксы того, что сейчас на экране: открытый лист и (у журнала) его активный вложенный лист.
    pub(in crate::level::scene) fn scrollable_boxes(&self) -> Vec<ScrollableBox> {
        let Some(name) = self.ui.screens.current_name() else {
            return Vec::new();
        };
        let Some(window) = self.ui.in_game_screens.get(name) else {
            return Vec::new();
        };
        let mut found = Vec::new();
        let (window_x, window_y) = window.origin();
        Self::collect_scrollable(window, name, (0, 0), &mut found);
        // Лист журнала рисуется ПОВЕРХ окна, регион виджета = регион + начало листа + начало окна ([`crate::level::ui::UiBuilder::screen_at`]).
        if name == "JournalScreen" {
            if let Some((sheet_name, sheet)) =
                journal_active_sheet(self.ui.screen_page).and_then(|sheet| {
                    self.ui
                        .in_game_screens
                        .get(sheet)
                        .map(|screen| (sheet, screen))
                })
            {
                Self::collect_scrollable(sheet, sheet_name, (window_x, window_y), &mut found);
            }
        }
        found
    }

    fn collect_scrollable(
        screen: &crate::logic::interface::Screen,
        name: &str,
        offset: (i32, i32),
        found: &mut Vec<ScrollableBox>,
    ) {
        let (origin_x, origin_y) = screen.origin();
        for widget in &screen.widgets {
            let Body::TextBox(text_box) = &widget.body else {
                continue;
            };
            // Окно реплики: `content` листается, хотя полосы у него нет (см. шапку модуля).
            let dialog_content = name == "DialogScreen" && widget.name == "content";
            if !widget.visible
                || (!dialog_content && (text_box.scroll.is_none() || text_box.console_mode))
            {
                continue;
            }
            let (left, top, right, bottom) = widget.region.bounds();
            let (shift_x, shift_y) = (origin_x + offset.0, origin_y + offset.1);
            found.push(ScrollableBox {
                screen: name.to_owned(),
                widget: widget.name.clone(),
                rect: [
                    left + shift_x,
                    top + shift_y,
                    right + shift_x,
                    bottom + shift_y,
                ],
            });
        }
    }

    /// Прокручиваемый текстбокс под точкой и стрелка, если точка легла на неё. Раскладку листов НЕ трогает: клик уже применил свою (размер холста клика может отличаться от кадрового).
    pub(in crate::level::scene) fn scrollable_box_at(
        &mut self,
        x: i32,
        y: i32,
    ) -> Option<(ScrollableBox, Option<Arrow>)> {
        for scrollable in self.scrollable_boxes() {
            let [left, top, right, bottom] = scrollable.rect;
            if x < left || x >= right || y < top || y >= bottom {
                continue;
            }
            let arrow = self.scroll_of(&scrollable).and_then(|scroll| {
                [Arrow::Up, Arrow::Down].into_iter().find(|arrow| {
                    let rect = text_scroll::arrow_rect(*arrow, right - left, bottom - top, &scroll);
                    x >= left + rect[0]
                        && x < left + rect[2]
                        && y >= top + rect[1]
                        && y < top + rect[3]
                })
            });
            return Some((scrollable, arrow));
        }
        None
    }

    fn scroll_of(&self, scrollable: &ScrollableBox) -> Option<crate::logic::interface::Scroll> {
        match &self
            .ui
            .in_game_screens
            .get(&scrollable.screen)?
            .widget(&scrollable.widget)?
            .body
        {
            Body::TextBox(text_box) => text_box.scroll.clone(),
            _ => None,
        }
    }

    /// Применить сдвиг к текстбоксу. `false` — применить нечего (нет текстбокса, гарнитуры, нет места).
    pub(in crate::level::scene) fn scroll_textbox(
        &mut self,
        scrollable: &ScrollableBox,
        op: ScrollOp,
    ) -> bool {
        let face = match self
            .ui
            .in_game_screens
            .get(&scrollable.screen)
            .and_then(|screen| screen.widget(&scrollable.widget))
            .map(|widget| &widget.body)
        {
            Some(Body::TextBox(text_box)) => text_box.style.font.clone(),
            _ => return false,
        };
        self.ensure_font(&face);
        let Some(font) = self.ui.resources.font(&face).cloned() else {
            return false;
        };
        let line = font.font.line_height as i32;
        let Some(widget) = self
            .ui
            .in_game_screens
            .get_mut(&scrollable.screen)
            .and_then(|screen| screen.widget_mut(&scrollable.widget))
        else {
            return false;
        };
        let (region_width, region_height) = (widget.region.width(), widget.region.height());
        let Body::TextBox(text_box) = &mut widget.body else {
            return false;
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
            ScrollOp::Mode(mode) => text_scroll::scroll_mode(before, mode, line, hidden),
            ScrollOp::Pixels(delta) => text_scroll::scroll_by(before, delta, hidden),
        };
        text_box.scroll_offset != before
    }

    /// Высота строки гарнитуры текстбокса — единица шага колеса.
    fn textbox_line_height(&mut self, scrollable: &ScrollableBox) -> Option<i32> {
        let face = match self
            .ui
            .in_game_screens
            .get(&scrollable.screen)?
            .widget(&scrollable.widget)
            .map(|widget| &widget.body)
        {
            Some(Body::TextBox(text_box)) => text_box.style.font.clone(),
            _ => return None,
        };
        self.ensure_font(&face);
        self.ui
            .resources
            .font(&face)
            .map(|font| font.font.line_height as i32)
    }

    /// Колесо над прокручиваемым текстбоксом: `{ДИЗ}` `sub_4879E0` — `высота строки × (колесо ÷ 40)`. `true` — колесо съедено текстбоксом (камера его не получает).
    pub(in crate::level::scene) fn wheel_over_textbox(&mut self, notches: f32) -> bool {
        if self.ui.screens.current_name().is_none() {
            return false;
        }
        let Some((x, y)) = self.input.cursor_screen.map(|(x, y)| (x as i32, y as i32)) else {
            return false;
        };
        // Лист стоит там, где его поставил последний кадр/клик; колесо может прийти раньше первого кадра нового размера.
        let (width, height) = self.ui_canvas_i32();
        self.layout_in_game_screens(width, height);
        let Some((scrollable, _)) = self.scrollable_box_at(x, y) else {
            return false;
        };
        if let Some(line) = self.textbox_line_height(&scrollable) {
            // Остаток копится на одном текстбоксе: курсор ушёл на другой — счёт с нуля.
            let mut carry = match self.ui.wheel_carry.take() {
                Some((screen, widget, carry))
                    if screen == scrollable.screen && widget == scrollable.widget =>
                {
                    carry
                }
                _ => 0.0,
            };
            let pixels = text_scroll::wheel_pixels(line, notches, &mut carry);
            self.ui.wheel_carry =
                Some((scrollable.screen.clone(), scrollable.widget.clone(), carry));
            self.scroll_textbox(&scrollable, ScrollOp::Pixels(pixels));
        }
        true
    }

    /// Какая из статик-стрелок окна реплики (`up`/`down`) стоит под точкой. `None` — окно реплики не открыто или точка мимо.
    fn dialog_arrow_at(&self, x: i32, y: i32) -> Option<Arrow> {
        if self.ui.screens.current_name() != Some("DialogScreen") {
            return None;
        }
        let widget = self
            .ui
            .in_game_screens
            .get("DialogScreen")?
            .hit_test(x, y)?;
        match widget.name.as_str() {
            "up" => Some(Arrow::Up),
            "down" => Some(Arrow::Down),
            _ => None,
        }
    }

    /// Нажатие левой над стрелкой текстбокса: шаг на нажатие и взвод повтора. `true` — клик съеден стрелкой.
    pub(in crate::level::scene) fn press_scroll_arrow(&mut self, x: i32, y: i32) -> bool {
        // `sub_45E930`: статики `up`/`down` окна реплики листают `content`; дописывание строки (ЛКМ по `content`) их клик не вызывает.
        if let Some(arrow) = self.dialog_arrow_at(x, y) {
            // `static_sound_click` стрелки (`mw_scroll_up`/`mw_scroll_down` из `DialogScreen.txt`) играет статик на нажатии ({ДИЗ sub_4BBF40}); повтор удержания звука не повторяет.
            let widget = match arrow {
                Arrow::Up => "up",
                Arrow::Down => "down",
            };
            self.play_static_click_sound("DialogScreen", widget);
            if let Some(scrollable) = self
                .scrollable_boxes()
                .into_iter()
                .find(|scrollable| scrollable.widget == "content")
            {
                self.scroll_textbox(&scrollable, ScrollOp::Mode(arrow.mode()));
                self.ui.scroll_hold = Some(ScrollHold {
                    screen: scrollable.screen,
                    widget: scrollable.widget,
                    arrow,
                    since_step: 0.0,
                });
                return true;
            }
        }
        let Some((scrollable, Some(arrow))) = self.scrollable_box_at(x, y) else {
            return false;
        };
        self.scroll_textbox(&scrollable, ScrollOp::Mode(arrow.mode()));
        self.ui.scroll_hold = Some(ScrollHold {
            screen: scrollable.screen,
            widget: scrollable.widget,
            arrow,
            since_step: 0.0,
        });
        true
    }

    /// Отпускание левой: повтор снимается.
    pub(in crate::level::scene) fn release_scroll_arrow(&mut self) {
        self.ui.scroll_hold = None;
    }

    /// Удержание стрелки: шаг не чаще `0.09` с (`{ДИЗ}` `sub_487B60`), пока курсор над той же стрелкой (`{ДИЗ}` `sub_4BD5F0`: ушёл курсор — события нет).
    pub(in crate::level::scene) fn tick_scroll_hold(&mut self, dt: f32) {
        let Some(hold) = self.ui.scroll_hold.as_mut() else {
            return;
        };
        hold.since_step += dt;
        if hold.since_step <= text_scroll::REPEAT_SECONDS {
            return;
        }
        let (screen, widget, arrow) = (hold.screen.clone(), hold.widget.clone(), hold.arrow);
        let Some((x, y)) = self.input.cursor_screen.map(|(x, y)| (x as i32, y as i32)) else {
            return;
        };
        let (scrollable, under) = if screen == "DialogScreen" {
            let Some(scrollable) = self
                .scrollable_boxes()
                .into_iter()
                .find(|scrollable| scrollable.widget == "content")
            else {
                return;
            };
            let Some(under) = self.dialog_arrow_at(x, y) else {
                return;
            };
            (scrollable, under)
        } else {
            let Some((scrollable, Some(under))) = self.scrollable_box_at(x, y) else {
                return;
            };
            (scrollable, under)
        };
        if scrollable.screen != screen || scrollable.widget != widget || under != arrow {
            return;
        }
        self.scroll_textbox(&scrollable, ScrollOp::Mode(arrow.mode()));
        if let Some(hold) = self.ui.scroll_hold.as_mut() {
            hold.since_step = 0.0;
        }
    }
}
