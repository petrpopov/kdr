//! Прокрутка `textbox`: сдвиг текста, шаги, раскладка рамки.
//!
//! `{ДИЗ}` `TextBox` (vtable `0x688DF4`): `+152` — высота уложенного текста, `+156` — сдвиг (`<= 0`, пикселей), `+148` — высота строки шрифта; «прячется ниже» = `+152` минус высота рамки. Слот 54 (`sub_487A90`) — сдвиг на N пикселей, слот 55 (`sub_487B60`, `+220`) — шаг по режиму.
//! Стрелки — два `static` с именами `up`/`down` (`sub_488040`, слот 50), создаются, если в таблице `textbox_scrollrequire` не ноль (`sub_48BE00`, ветка `0x48C012`).

use crate::logic::interface::{Align, Scroll};
use crate::model::font::Font;
use crate::model::text::layout_paragraph;

/// `{ДИЗ}` `sub_4879E0` (слот 33, колесо): сдвиг = высота строки × (колесо ÷ 40); колесо оригинала — сырые 120 на щелчок.
pub const WHEEL_DIVISOR: i32 = 40;

/// Сырые единицы колеса на один щелчок (`WM_MOUSEWHEEL`, `{ДИЗ}` `sub_4AD130` case 14).
pub const WHEEL_UNITS_PER_NOTCH: f32 = 120.0;

/// Пиксельная прокрутка колеса (`f64`, как отдаёт окно) → щелчки: деление на
/// [`WHEEL_UNITS_PER_NOTCH`] в `f64`, затем сжатие в `f32` — тот же порядок, что у прежних
/// литералов `(y / 120.0) as f32` в трёх обработчиках колеса.
#[must_use]
pub fn wheel_pixels_to_notches(pixels: f64) -> f32 {
    (pixels / f64::from(WHEEL_UNITS_PER_NOTCH)) as f32
}

/// `{ДИЗ}` `sub_487B60` (`0x487B60`): повтор при удержании стрелки не чаще чем раз в `0.09` с (`fcomp 0.090000004`).
pub const REPEAT_SECONDS: f32 = 0.09;

/// Режимы слота 55 (`+220`): `switch (a2)` в `sub_487B60`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollMode {
    /// `case 0`: строка вверх (к началу текста).
    LineUp = 0,
    /// `case 1`: строка вниз.
    LineDown = 1,
    /// `case 2`: в самое начало.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    Top = 2,
    /// `case 3`: в самый конец.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    Bottom = 3,
}

/// Ширина, в которую укладывается текст: рамка минус ширина стрелок (`{ДИЗ}` `sub_4883B0`: `v26 = v8 - v5`, `v5` — ширина виджета `+140`). Без полосы прокрутки — вся рамка.
#[must_use]
pub fn layout_width(region_width: i32, scroll: Option<&Scroll>) -> i32 {
    region_width - scroll.map_or(0, |scroll| scroll.width)
}

/// Обратно в байты, на которых работает текстовый конвейер движка: строки порта уже декодированы из CP1251 (`Table::parse`), а [`crate::model::text`] и шрифт — байтовые машины (таблица глифов на 256 по байту CP1251, перенос считает байты). Символ вне CP1251 отбрасывается — как `Font::glyph`: перо над ним не двигается.
#[must_use]
pub fn cp1251_bytes(text: &str) -> Vec<u8> {
    mll_core::text::encode_cp1251_lossy(text)
}

/// Высота уложенного текста (`+152`): строки × высота строки, пишется и при переполнении ([`crate::model::text::Paragraph::total_height`]).
#[must_use]
pub fn content_height(
    font: &Font,
    text: &str,
    align: Align,
    region_width: i32,
    region_height: i32,
    scroll: Option<&Scroll>,
) -> i32 {
    let width = layout_width(region_width, scroll);
    if width <= 0 || region_height <= 0 {
        return 0;
    }
    layout_paragraph(
        font,
        &cp1251_bytes(text),
        align.horizontal(),
        align.vertical(),
        width as u32,
        region_height as u32,
        0,
    )
    .total_height
}

/// Сколько текста спрятано сверх рамки: `max(высота текста − высота рамки, 0)`.
#[must_use]
pub fn overflow(content_height: i32, view_height: i32) -> i32 {
    (content_height - view_height).max(0)
}

/// `{ДИЗ}` `sub_487A90` (слот 54): сдвинуть текст на `delta` пикселей. `delta > 0` — к началу (сдвиг тянется к нулю), `delta <= 0` — вниз, но не дальше конца (`сдвиг + спрятанное`).
#[must_use]
pub fn scroll_by(offset: i32, delta: i32, overflow: i32) -> i32 {
    if delta > 0 {
        offset + delta.min(-offset)
    } else {
        let remaining = (offset + overflow).max(0);
        offset - (-delta).min(remaining).max(0)
    }
}

/// `{ДИЗ}` `sub_487B60` (слот 55): шаг по режиму; `line` — высота строки (`+148`, из шрифта `sub_4B8E80`).
#[must_use]
pub fn scroll_mode(offset: i32, mode: ScrollMode, line: i32, overflow: i32) -> i32 {
    match mode {
        ScrollMode::LineUp => offset + line.min(-offset),
        ScrollMode::LineDown => {
            let remaining = (offset + overflow).max(0);
            offset - line.min(remaining).max(0)
        }
        ScrollMode::Top => 0,
        ScrollMode::Bottom => -overflow.max(0),
    }
}

/// Колесо: `{ДИЗ}` `sub_4879E0` — `высота строки × (колесо ÷ 40)`, положительное колесо (от себя) листает к началу. `wheel_notches` — щелчки порта (знак как у `WM_MOUSEWHEEL`).
/// `carry` — сырые единицы, не набравшие целого шага (`|carry| < 40`). Оригинал делит каждое событие отдельно и остаток теряет: под Windows щелчок даёт 120, и потерь нет. Тачпад и плавное колесо macOS шлют поток мелких событий (по нескольку единиц), и при делении по одному каждое давало ноль строк — текст не листался вовсе. Решение порта: остаток переносится в следующее событие; целый щелчок по-прежнему даёт ровно три строки.
#[must_use]
pub fn wheel_pixels(line: i32, wheel_notches: f32, carry: &mut f32) -> i32 {
    // Тысячные доли единицы срезаются: иначе `10 / 120 × 120` в f32 даёт 9.99999, и четыре события не добирали бы шаг.
    let raw = ((*carry + wheel_notches * WHEEL_UNITS_PER_NOTCH) * 1000.0).round() / 1000.0;
    let steps = (raw / WHEEL_DIVISOR as f32).trunc();
    *carry = raw - steps * WHEEL_DIVISOR as f32;
    line * steps as i32
}

/// Стрелка `textbox`: какая из двух.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arrow {
    Up,
    Down,
}

impl Arrow {
    /// Режим шага, который шлёт стрелка (`{ДИЗ}` `sub_487920`: `up` → `+220(0, 1)`, `down` → `+220(1, 1)`).
    #[must_use]
    pub fn mode(self) -> ScrollMode {
        match self {
            Arrow::Up => ScrollMode::LineUp,
            Arrow::Down => ScrollMode::LineDown,
        }
    }
}

/// Квадраты стрелок ВНУТРИ рамки текстбокса `width × height` (`{ДИЗ}` `sub_488040`): `up` — правый верхний угол, `down` — правый нижний, размер `scrollwidth × scrollheight`. Порядок: `[left, top, right, bottom]`.
#[must_use]
pub fn arrow_rect(arrow: Arrow, width: i32, height: i32, scroll: &Scroll) -> [i32; 4] {
    let left = width - scroll.width;
    match arrow {
        Arrow::Up => [left, 0, width, scroll.height],
        Arrow::Down => [left, height - scroll.height, width, height],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `sub_487A90` вверх тянет к нулю и не переходит его.
    #[test]
    fn scrolling_up_stops_at_the_start() {
        assert_eq!(scroll_by(-30, 10, 100), -20);
        assert_eq!(scroll_by(-5, 40, 100), 0, "не дальше начала");
        assert_eq!(scroll_by(0, 40, 100), 0);
    }

    /// `sub_487A90` вниз не уходит дальше спрятанного: `сдвиг + спрятанное` — потолок.
    #[test]
    fn scrolling_down_stops_at_the_end() {
        assert_eq!(scroll_by(0, -10, 100), -10);
        assert_eq!(scroll_by(-95, -10, 100), -100, "не дальше конца текста");
        assert_eq!(scroll_by(0, -10, 0), 0, "текст помещается — идти некуда");
    }

    /// `sub_487B60`: строка вверх/вниз, начало, конец.
    #[test]
    fn modes_step_by_one_line_and_jump_to_the_ends() {
        assert_eq!(scroll_mode(0, ScrollMode::LineDown, 13, 100), -13);
        assert_eq!(scroll_mode(-13, ScrollMode::LineUp, 13, 100), 0);
        assert_eq!(scroll_mode(-95, ScrollMode::LineDown, 13, 100), -100);
        assert_eq!(scroll_mode(0, ScrollMode::LineUp, 13, 100), 0);
        assert_eq!(scroll_mode(-40, ScrollMode::Top, 13, 100), 0);
        assert_eq!(scroll_mode(0, ScrollMode::Bottom, 13, 100), -100);
        assert_eq!(scroll_mode(0, ScrollMode::Bottom, 13, 0), 0);
    }

    /// Щелчок колеса = три строки: `120 ÷ 40`, знак «от себя» — к началу.
    #[test]
    fn a_wheel_notch_is_three_lines() {
        let mut carry = 0.0;
        assert_eq!(wheel_pixels(13, 1.0, &mut carry), 39);
        assert_eq!(wheel_pixels(13, -1.0, &mut carry), -39);
        assert_eq!(wheel_pixels(13, 0.0, &mut carry), 0);
        assert_eq!(carry, 0.0, "целые щелчки остатка не оставляют");
    }

    /// Мелкие события (10 сырых единиц, как у тачпада) копятся: четвёртое добирает 40 — шаг на строку, двенадцать вместе — щелчок, три строки.
    #[test]
    fn small_wheel_events_add_up_to_whole_lines() {
        let mut carry = 0.0;
        let small = -10.0 / WHEEL_UNITS_PER_NOTCH;
        let steps: Vec<i32> = (0..12)
            .map(|_| wheel_pixels(13, small, &mut carry))
            .collect();
        assert_eq!(steps, [0, 0, 0, -13, 0, 0, 0, -13, 0, 0, 0, -13]);
        assert!(carry.abs() < 1e-3);
    }

    /// Рамка `113,134,599,422` с полосой 13x13: стрелки в правых углах.
    #[test]
    fn arrows_sit_in_the_right_corners() {
        let scroll = Scroll {
            up_image: String::new(),
            down_image: String::new(),
            width: 13,
            height: 13,
        };
        assert_eq!(arrow_rect(Arrow::Up, 486, 288, &scroll), [473, 0, 486, 13]);
        assert_eq!(
            arrow_rect(Arrow::Down, 486, 288, &scroll),
            [473, 275, 486, 288]
        );
        assert_eq!(layout_width(486, Some(&scroll)), 473);
        assert_eq!(layout_width(486, None), 486);
    }
}
