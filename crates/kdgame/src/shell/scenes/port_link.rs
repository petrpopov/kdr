//! Строка «KDRPort <версия> · github.com/petrpopov/kdr» внизу главного меню: щелчок открывает страницу проекта в браузере. {ОТСТ добавка порта}: у оригинала ссылки нет, форма `MainMenu.txt` не меняется — строка рисуется поверх холста 800×600 в тёмной панели над строкой авторских прав.

use skin_ui::raster::Canvas;
use skin_ui::text::TextRenderer;
use skin_ui::widget::Rect;

/// Размер шрифта, пиксели холста (просьба владельца 2026-10-14: крупнее, было 11 — мельче строки авторских прав).
const PX: f32 = 13.0;
/// Правый край строки на холсте 800×600 — внутренний край нижней тёмной панели меню.
const RIGHT: i32 = 615;
/// Верх строки на холсте: над нижней кромкой панели (≈ 557) и строкой авторских прав.
const TOP: i32 = 537;
/// Высота строки с подчёркиванием (и с запасом для щелчка).
const HEIGHT: i32 = 17;
/// Обычный цвет — как светло-серая строка авторских прав фона; под курсором — белый.
const COLOR: u32 = 0xFFB4_B4B4;
const HOVER_COLOR: u32 = 0xFFFF_FFFF;

/// Текст строки.
#[must_use]
pub fn text() -> String {
    format!(
        "{} · {}",
        options::links::version_line(),
        options::links::GITHUB_URL.trim_start_matches("https://")
    )
}

/// Прямоугольник строки на холсте (правое выравнивание по [`RIGHT`]).
#[must_use]
pub fn rect(font: &TextRenderer) -> Rect {
    let width = font.measure(&text(), PX);
    Rect::new(RIGHT - width - 1, TOP, RIGHT + 2, TOP + HEIGHT)
}

/// Состояние строки-ссылки: под курсором ли она и нажата ли на ней кнопка.
#[derive(Default)]
pub struct PortLink {
    hover: bool,
    pressed: bool,
}

impl PortLink {
    /// Курсор сдвинулся; `true` — строку нужно перерисовать.
    pub fn on_move(&mut self, rect: Rect, (x, y): (i32, i32)) -> bool {
        let hover = rect.contains(x, y);
        let changed = hover != self.hover;
        self.hover = hover;
        changed
    }

    /// Кнопка нажата; `true` — нажатие на строке (форма его не получает).
    pub fn on_down(&mut self, rect: Rect, (x, y): (i32, i32)) -> bool {
        self.pressed = rect.contains(x, y);
        self.pressed
    }

    /// Кнопка отпущена; `true` — щелчок по строке (нажали и отпустили на ней): открыть страницу.
    pub fn on_up(&mut self, rect: Rect, (x, y): (i32, i32)) -> bool {
        let fired = self.pressed && rect.contains(x, y);
        self.pressed = false;
        fired
    }

    /// Нарисовать строку; под курсором — белым и с подчёркиванием.
    pub fn draw(&self, canvas: &mut Canvas, font: &TextRenderer) {
        let rect = rect(font);
        let color = if self.hover { HOVER_COLOR } else { COLOR };
        font.draw_str(canvas, rect.l + 1, rect.t + 2, &text(), PX, color);
        if self.hover {
            let y = (rect.t + HEIGHT - 1).clamp(0, canvas.h as i32 - 1) as u32;
            for x in rect.l.max(0)..rect.r.min(canvas.w as i32) {
                canvas.px[(y * canvas.w + x as u32) as usize] = color;
            }
        }
    }

    /// Открыть страницу проекта; отказ системы — строка в журнал.
    pub fn open() {
        if let Err(error) = crate::core::browser::open_url(options::links::GITHUB_URL) {
            eprintln!("kdr menu: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn font() -> TextRenderer {
        TextRenderer::from_bytes(skin_ui::text::BUNDLED_FONT)
    }

    #[test]
    fn the_line_names_the_version_and_fits_the_menu_canvas() {
        let rect = rect(&font());
        assert!(text().contains(options::links::VERSION));
        assert!(text().contains("github.com/petrpopov/kdr"));
        assert!(rect.l > 100 && rect.r <= 800 && rect.b <= 600, "{rect:?}");
        // Строка с коммитом (сборка не с метки) тоже помещается в нижнюю тёмную панель меню (≈ 130..615).
        let long = format!(
            "KDRPort {} · github.com/petrpopov/kdr",
            options::links::format_version(options::links::VERSION, Some("abcdef0"), None)
        );
        assert!(RIGHT - font().measure(&long, PX) > 130, "{long}");
    }

    #[test]
    fn a_click_fires_only_when_pressed_and_released_on_the_line() {
        let rect = rect(&font());
        let inside = (rect.l + 2, rect.t + 2);
        let outside = (rect.l - 20, rect.t + 2);
        let mut link = PortLink::default();
        assert!(link.on_move(rect, inside));
        assert!(!link.on_move(rect, inside));
        assert!(link.on_down(rect, inside));
        assert!(link.on_up(rect, inside));
        assert!(!link.on_down(rect, outside));
        assert!(!link.on_up(rect, inside), "нажали мимо — не щелчок");
        assert!(link.on_down(rect, inside));
        assert!(!link.on_up(rect, outside), "увели курсор — не щелчок");
    }

    #[test]
    fn drawing_changes_pixels_inside_the_line_only() {
        let font = font();
        let rect = rect(&font);
        let mut canvas = Canvas::new(800, 600);
        canvas.fill(0xFF00_0000);
        PortLink::default().draw(&mut canvas, &font);
        let lit = (0..canvas.h)
            .flat_map(|y| (0..canvas.w).map(move |x| (x, y)))
            .filter(|&(x, y)| canvas.get(x, y) != 0xFF00_0000)
            .collect::<Vec<_>>();
        assert!(!lit.is_empty());
        let outside: Vec<_> = lit
            .iter()
            .filter(|&&(x, y)| !rect.contains(x as i32, y as i32))
            .collect();
        assert!(outside.is_empty(), "{rect:?} {outside:?}");
    }
}
