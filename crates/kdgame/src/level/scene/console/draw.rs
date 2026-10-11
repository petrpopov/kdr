//! Рисование консоли: полупрозрачная панель на верхней половине кадра, вывод снизу вверх, строка ввода внизу панели.
use crate::level::scene::*;

/// Доля высоты кадра под панель.
const PANEL_FRACTION: f32 = 0.5;
/// Непрозрачность фона панели (просьба владельца 2026-10-11: плотнее, было 0.78).
const PANEL_ALPHA: f32 = 0.9;
/// Гарнитура консоли: `msg_b` (высота строки 18) крупнее `tip`; догружается при открытии консоли, без неё — `tip`.
pub(super) const FONT: &str = "msg_b";
/// Поля панели, логические пиксели.
const MARGIN: i32 = 6;

/// Уложить `text` в строки не шире `max_width` по замеру `measure`; пустая строка остаётся одной пустой.
fn wrap(text: &str, max_width: i32, measure: &dyn Fn(&str) -> i32) -> Vec<String> {
    let mut rows = Vec::new();
    let mut current = String::new();
    for ch in text.chars() {
        current.push(ch);
        if measure(&current) > max_width && current.chars().count() > 1 {
            current.pop();
            rows.push(std::mem::take(&mut current));
            current.push(ch);
        }
    }
    rows.push(current);
    rows
}

impl GameScene {
    /// Консоль поверх кадра интерфейса; холст — логические пиксели (`width`×`height`).
    pub(in crate::level::scene) fn draw_console(
        &self,
        builder: &mut crate::level::ui::UiBuilder<'_>,
        width: i32,
        height: i32,
        clip: crate::level::ui::Rect,
    ) {
        use crate::level::{banners, ui};
        let console = &self.debug.console;
        if !console.open || width <= 0 || height <= 0 || !crate::core::dev_mode::console_allowed() {
            return;
        }
        let (font_name, face) = match self.ui.resources.font(FONT) {
            Some(face) => (FONT, face),
            None => match self.ui.resources.font(banners::FONT) {
                Some(face) => (banners::FONT, face),
                None => return,
            },
        };
        let panel_height = ((height as f32 * PANEL_FRACTION) as i32).max(80);
        builder.fill(
            [0.0, 0.0, 0.0, PANEL_ALPHA],
            [0, 0, width, panel_height],
            clip,
        );
        // Нижняя черта панели.
        builder.fill(
            ui::text_color(0x0060_6060),
            [0, panel_height - 1, width, panel_height],
            clip,
        );
        let line_height = face.font.line_height as i32;
        let measure = |text: &str| face.font.measure(text);
        let text_width = (width - 2 * MARGIN).max(16);
        // Строка ввода — внизу панели; с кареткой, мигающей по часам уровня.
        let input_y = panel_height - MARGIN - line_height;
        let caret = if (self.world.clock_seconds * 2.0) as i64 % 2 == 0 {
            "_"
        } else {
            " "
        };
        let prompt = format!("> {}{caret}", console.input);
        // Длинный ввод показывается хвостом, чтобы каретка не уходила за край.
        let mut shown = prompt.as_str();
        while measure(shown) > text_width && shown.chars().count() > 1 {
            let cut = shown.char_indices().nth(1).map_or(shown.len(), |(i, _)| i);
            shown = &shown[cut..];
        }
        builder.line(
            font_name,
            shown,
            MARGIN,
            input_y,
            ui::text_color(0x00FF_FF00),
            clip,
        );
        // Вывод: с конца, минус отмотанное; строки переносятся по ширине панели.
        let rows_fit = ((input_y - MARGIN) / line_height.max(1)).max(0) as usize;
        let mut rows: Vec<String> = Vec::new();
        for line in console.lines.iter().rev().skip(console.scroll) {
            let mut pieces = wrap(line, text_width, &measure);
            pieces.reverse();
            rows.extend(pieces);
            if rows.len() >= rows_fit {
                break;
            }
        }
        rows.truncate(rows_fit);
        for (index, row) in rows.iter().enumerate() {
            let y = input_y - line_height * (index as i32 + 1);
            builder.line(font_name, row, MARGIN, y, ui::text_color(0x00FF_FFFF), clip);
        }
        if console.scroll > 0 {
            let marker = format!(
                "^ отмотано на {} строк (PgDn / колесо вниз)",
                console.scroll
            );
            let marker_x = (width - MARGIN - measure(&marker)).max(MARGIN);
            builder.line(
                font_name,
                &marker,
                marker_x,
                MARGIN,
                ui::text_color(0x00A0_A0A0),
                clip,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrapping_breaks_long_text_and_keeps_short_and_empty_lines() {
        let measure = |text: &str| text.chars().count() as i32 * 10;
        assert_eq!(wrap("abc", 50, &measure), ["abc"]);
        assert_eq!(wrap("abcdefgh", 50, &measure), ["abcde", "fgh"]);
        assert_eq!(wrap("", 50, &measure), [""]);
    }
}
