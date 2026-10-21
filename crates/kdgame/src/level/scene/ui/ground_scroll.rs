//! Прокрутка полки земли (`S_GROUND`) в `InventoryScreen` и `TradeScreen`: кнопки `ground_to_left`/`ground_to_right` и колесо.
//!
//! {ДИЗ} Смещение — в КЛЕТКАХ, хранит его объект слота (`slot+0x20`), двигает `sub_485F60` с зажимом в `[ширина_видимая − ширина_сетки, 0]` ([`crate::logic::slot_view::SlotLayout::scroll_ground`]).
//! Кнопки (`sub_46D370` инвентаря, `sub_489610` торговли): нажатие (событие 2) — шаг на одну клетку (`ground_to_left` `+1`, `ground_to_right` `−1`, `push 1`/`push −1` у `0x46D40A`/`0x46D4AC`);
//! удержание (событие 4) дольше [`GROUND_REPEAT_DELAY`] — шаг КАЖДЫЙ кадр: второй порог `0.1` с не работает, `t_последний` пишется только нажатием.
//! Колесо над полкой (`SESlotView` слот 33, `sub_485A50`): `колесо / 40` клеток, тот же делитель, что у текстбоксов.
//! Сброс в `0` (`sub_4869D0`) — `Fill` полки при открытии экрана и смене бойца: порт хранит, ЧЬЯ прокрутка ([`GroundScroll::owner`]), и для другого бойца читает `0`.

use crate::level::scene::*;

/// {ДИЗ} `dword_683710` = `0.6`: сколько держать кнопку, прежде чем прокрутка пойдёт сама.
pub(in crate::level::scene) const GROUND_REPEAT_DELAY: f32 = 0.6;

/// Прокрутка полки одного экрана.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(in crate::level::scene) struct GroundScroll {
    /// Клетки, `<= 0`.
    pub(in crate::level::scene) offset: i32,
    /// Чья полка прокручена: `Fill` при смене бойца сбрасывает смещение, у порта — чтение `0` для другого тела.
    pub(in crate::level::scene) owner: Option<usize>,
}

impl GroundScroll {
    /// Смещение для полки бойца `body`.
    #[must_use]
    pub(in crate::level::scene) fn for_body(self, body: usize) -> i32 {
        if self.owner == Some(body) {
            self.offset
        } else {
            0
        }
    }
}

/// Зажатая кнопка прокрутки полки.
#[derive(Debug, Clone)]
pub(in crate::level::scene) struct GroundHold {
    pub(in crate::level::scene) screen: String,
    pub(in crate::level::scene) widget: String,
    /// Секунд с нажатия.
    pub(in crate::level::scene) held: f32,
}

/// Шаг кнопки: `ground_to_left` показывает левее (`+1`), `ground_to_right` — правее (`−1`).
fn arrow_step(widget: &str) -> Option<i32> {
    match widget {
        "ground_to_left" => Some(1),
        "ground_to_right" => Some(-1),
        _ => None,
    }
}

impl GameScene {
    /// Сдвинуть полку открытого экрана на `dx` клеток (с зажимом). `false` — экран без полки или боец не выбран.
    pub(in crate::level::scene) fn scroll_ground_by(&mut self, dx: i32) -> bool {
        use crate::logic::screens::GameScreenState;
        let Some(body) = self.world.selected else {
            return false;
        };
        let (layout, state) = match self.ui.screens.current() {
            GameScreenState::Inventory => {
                (self.inventory_layout(), &mut self.inventory.ground_scroll)
            }
            GameScreenState::Trade => (self.trade_layout(), &mut self.trade.ground_scroll),
            _ => return false,
        };
        let Some(mut layout) = layout else {
            return false;
        };
        let current = state.for_body(body);
        let applied = layout.scroll_ground(current + dx);
        *state = GroundScroll {
            offset: applied,
            owner: Some(body),
        };
        true
    }

    /// Нажатие ЛКМ: если под курсором кнопка полки — шаг и начало удержания. `true` — нажатие поглощено.
    pub(in crate::level::scene) fn press_ground_arrow(&mut self, x: i32, y: i32) -> bool {
        let Some(name) = self.ui.screens.current_name() else {
            return false;
        };
        if name != "InventoryScreen" && name != "TradeScreen" {
            return false;
        }
        let Some(widget) = self
            .ui
            .in_game_screens
            .get(name)
            .and_then(|screen| screen.hit_test(x, y))
            .map(|widget| widget.name.clone())
        else {
            return false;
        };
        let Some(dx) = arrow_step(&widget) else {
            return false;
        };
        let screen = name.to_owned();
        self.scroll_ground_by(dx);
        self.ui.ground_hold = Some(GroundHold {
            screen,
            widget,
            held: 0.0,
        });
        true
    }

    /// Отпускание ЛКМ: удержание снимается.
    pub(in crate::level::scene) fn release_ground_arrow(&mut self) {
        self.ui.ground_hold = None;
    }

    /// Кадр удержания: после [`GROUND_REPEAT_DELAY`] — шаг каждый кадр, пока курсор над той же кнопкой.
    pub(in crate::level::scene) fn tick_ground_hold(&mut self, dt: f32) {
        let Some(hold) = self.ui.ground_hold.as_mut() else {
            return;
        };
        hold.held += dt;
        if hold.held <= GROUND_REPEAT_DELAY {
            return;
        }
        let (screen, widget) = (hold.screen.clone(), hold.widget.clone());
        if self.ui.screens.current_name() != Some(screen.as_str()) {
            self.ui.ground_hold = None;
            return;
        }
        let Some((x, y)) = self.input.cursor_screen.map(|(x, y)| (x as i32, y as i32)) else {
            return;
        };
        let under = self
            .ui
            .in_game_screens
            .get(&screen)
            .and_then(|sheet| sheet.hit_test(x, y))
            .map(|widget| widget.name.clone());
        if under.as_deref() != Some(widget.as_str()) {
            return;
        }
        if let Some(dx) = arrow_step(&widget) {
            self.scroll_ground_by(dx);
        }
    }

    /// Колесо над полкой земли открытого экрана: `колесо / 40` клеток, остаток копится, как у текстбоксов. `true` — колесо поглощено.
    pub(in crate::level::scene) fn wheel_over_ground(&mut self, notches: f32) -> bool {
        use crate::logic::screens::GameScreenState;
        let Some(name) = self.ui.screens.current_name() else {
            return false;
        };
        let Some((x, y)) = self.input.cursor_screen.map(|(x, y)| (x as i32, y as i32)) else {
            return false;
        };
        let (width, height) = self.ui_canvas_i32();
        self.layout_in_game_screens(width, height);
        let Some((origin_x, origin_y)) = self
            .ui
            .in_game_screens
            .get(name)
            .map(crate::logic::interface::Screen::origin)
        else {
            return false;
        };
        let screen = name.to_owned();
        let layout = match self.ui.screens.current() {
            GameScreenState::Inventory => self.inventory_layout(),
            GameScreenState::Trade => self.trade_layout(),
            _ => return false,
        };
        let Some(layout) = layout else {
            return false;
        };
        let (local_x, local_y) = (x - origin_x, y - origin_y);
        let over_ground = layout.groups.iter().any(|group| {
            let [left, top, right, bottom] = group.def.region();
            group.strategy.kind == crate::logic::slots::StrategyKind::Ground
                && (left..right).contains(&local_x)
                && (top..bottom).contains(&local_y)
        });
        if !over_ground {
            return false;
        }
        let mut carry = match self.ui.wheel_carry.take() {
            Some((carry_screen, widget, carry))
                if carry_screen == screen && widget == "S_GROUND" =>
            {
                carry
            }
            _ => 0.0,
        };
        let dx = crate::logic::text_scroll::wheel_pixels(1, notches, &mut carry);
        self.ui.wheel_carry = Some((screen, "S_GROUND".to_owned(), carry));
        if dx != 0 {
            self.scroll_ground_by(dx);
        }
        true
    }
}
