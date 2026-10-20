//! Рисование консоли: полупрозрачная панель на верхней половине кадра, вывод снизу вверх, строка ввода внизу панели.
//!
//! Ссылки `http(s)://…` в выводе рисуются своим цветом; под курсором — светлее и с подчёркиванием, щелчок открывает адрес в браузере ([`super::LinkHit`]).
use crate::level::scene::*;
use std::ops::Range;

/// Гарнитура консоли: `msg_b` (высота строки 18) крупнее `tip`; догружается при открытии консоли, без неё — `tip`.
pub(super) const FONT: &str = "msg_b";
/// Поля панели, логические пиксели.
const MARGIN: i32 = 6;
/// Цвет обычного вывода.
const TEXT_COLOR: u32 = 0x00FF_FFFF;
/// Цвет ссылки и ссылки под курсором.
const LINK_COLOR: u32 = 0x0070_B8FF;
const LINK_HOVER_COLOR: u32 = 0x00C8_E8FF;

/// Уложить `text` в строки не шире `max_width` по замеру `measure`: байтовые границы кусков; пустая строка остаётся одним пустым куском.
fn wrap(text: &str, max_width: i32, measure: &dyn Fn(&str) -> i32) -> Vec<Range<usize>> {
    let mut rows = Vec::new();
    let mut start = 0;
    for (index, ch) in text.char_indices() {
        let end = index + ch.len_utf8();
        if index > start && measure(&text[start..end]) > max_width {
            rows.push(start..index);
            start = index;
        }
    }
    rows.push(start..text.len());
    rows
}

/// Кусок экранной строки: байтовые границы в исходной строке вывода и адрес, если это часть ссылки.
#[derive(Debug, PartialEq, Eq)]
struct Segment {
    range: Range<usize>,
    url: Option<String>,
}

/// Разрезать кусок `row` строки `line` по ссылкам `urls` (границы ссылок — в той же строке).
fn segments(line: &str, row: &Range<usize>, urls: &[Range<usize>]) -> Vec<Segment> {
    let mut out = Vec::new();
    let mut at = row.start;
    for url in urls {
        let (start, end) = (url.start.max(row.start), url.end.min(row.end));
        if start >= end {
            continue;
        }
        if at < start {
            out.push(Segment {
                range: at..start,
                url: None,
            });
        }
        out.push(Segment {
            range: start..end,
            url: Some(line[url.clone()].to_owned()),
        });
        at = end;
    }
    if at < row.end || out.is_empty() {
        out.push(Segment {
            range: at..row.end,
            url: None,
        });
    }
    out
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
        console.links.borrow_mut().clear();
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
        // Доля высоты и непрозрачность панели — параметры порта `console.panel_fraction`/`panel_alpha` ([`crate::core::tuning`]).
        let panel = &crate::core::tuning::tuning().console;
        let panel_height = ((height as f32 * panel.panel_fraction) as i32).max(80);
        builder.fill(
            [0.0, 0.0, 0.0, panel.panel_alpha],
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
        // Вывод: с конца, минус отмотанное; строки переносятся по ширине панели. Экранная строка = (строка вывода, её кусок).
        let rows_fit = ((input_y - MARGIN) / line_height.max(1)).max(0) as usize;
        let mut rows: Vec<(&str, Range<usize>)> = Vec::new();
        for line in console.lines.iter().rev().skip(console.scroll) {
            let pieces = wrap(line, text_width, &measure);
            rows.extend(pieces.into_iter().rev().map(|piece| (line.as_str(), piece)));
            if rows.len() >= rows_fit {
                break;
            }
        }
        rows.truncate(rows_fit);
        // Сначала раскладка кусков и прямоугольники ссылок: подсветка зависит от того, над какой ссылкой курсор (ссылка, перенесённая на две строки, светится целиком).
        let mut placed: Vec<(String, i32, i32, Option<String>)> = Vec::new();
        let mut links = Vec::new();
        for (index, (line, row)) in rows.iter().enumerate() {
            let y = input_y - line_height * (index as i32 + 1);
            let urls = options::links::find_urls(line);
            for segment in segments(line, row, &urls) {
                let x = MARGIN + measure(&line[row.start..segment.range.start]);
                let text = line[segment.range.clone()].to_owned();
                if let Some(url) = &segment.url {
                    links.push(super::LinkHit {
                        rect: [x, y, x + measure(&text), y + line_height],
                        url: url.clone(),
                    });
                }
                placed.push((text, x, y, segment.url));
            }
        }
        let hovered = self
            .input
            .cursor_screen
            .and_then(|(x, y)| super::link_at(&links, x as i32, y as i32))
            .map(str::to_owned);
        for (text, x, y, url) in &placed {
            let color = match url {
                None => TEXT_COLOR,
                Some(url) if hovered.as_ref() == Some(url) => LINK_HOVER_COLOR,
                Some(_) => LINK_COLOR,
            };
            builder.line(font_name, text, *x, *y, ui::text_color(color), clip);
            if url.is_some() && *url == hovered {
                let underline = y + line_height - 2;
                builder.fill(
                    ui::text_color(color),
                    [*x, underline, x + measure(text), underline + 1],
                    clip,
                );
            }
        }
        *console.links.borrow_mut() = links;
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
        assert_eq!(wrap("abc", 50, &measure), vec![(0..3)]);
        assert_eq!(wrap("abcdefgh", 50, &measure), [0..5, 5..8]);
        assert_eq!(wrap("", 50, &measure), vec![(0..0)]);
        assert_eq!(
            wrap("абвгд", 20, &measure),
            [0..4, 4..8, 8..10],
            "границы по знакам, не по байтам"
        );
    }

    #[test]
    fn a_row_is_cut_into_plain_text_and_link_pieces() {
        let line = "сайт: https://a.b/c и всё";
        let urls = options::links::find_urls(line);
        let pieces = segments(line, &(0..line.len()), &urls);
        let texts: Vec<_> = pieces
            .iter()
            .map(|piece| (&line[piece.range.clone()], piece.url.as_deref()))
            .collect();
        assert_eq!(
            texts,
            [
                ("сайт: ", None),
                ("https://a.b/c", Some("https://a.b/c")),
                (" и всё", None)
            ]
        );
        // Ссылка, разрезанная переносом: второй кусок строки несёт тот же полный адрес.
        let start = line.find("a.b").unwrap();
        let tail = segments(line, &(start..line.len()), &urls);
        assert_eq!(tail[0].url.as_deref(), Some("https://a.b/c"));
        assert_eq!(&line[tail[0].range.clone()], "a.b/c");
        assert_eq!(
            segments("", &(0..0), &[]),
            [Segment {
                range: 0..0,
                url: None
            }]
        );
    }
}
