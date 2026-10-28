//! Строка «KDRPort <версия> · github.com/petrpopov/kdr» на главном меню: щелчок открывает страницу проекта в браузере. {ОТСТ добавка порта}: у оригинала ссылки нет, форма `MainMenu.txt` не меняется — строка рисуется поверх холста 800×600. Строка стоит слева внизу над номером версии или логотипом (просьба владельца 2026-10-18), высота своя у каждой игры ([`place`]).

use crate::core::game_dir::GameKind;
use skin_ui::raster::Canvas;
use skin_ui::text::TextRenderer;
use skin_ui::widget::Rect;

/// Размер шрифта, пиксели холста (просьба владельца 2026-10-14: крупнее, было 11 — мельче строки авторских прав).
const PX: f32 = 13.0;
/// Высота одной строчки с подчёркиванием (и с запасом для щелчка).
const HEIGHT: i32 = 17;
/// Обычный цвет — как светло-серая строка авторских прав фона; под курсором — белый.
const COLOR: u32 = 0xFFB4_B4B4;
const HOVER_COLOR: u32 = 0xFFFF_FFFF;

/// Место строки на фоне меню игры: левый край и верх (холст 800×600; подобрано по картинкам фона).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Place {
    left: i32,
    top: i32,
}

/// Место строки для игры `game`:
/// * ремастер и доремастер — тёмная полоса левой панели между нижней рамкой окошек (≈ 497) и плашкой «ver. 2.04» / логотипом «Бука» (≈ 550–558); дальше рамки строка идёт по тёмному низу картинки;
/// * ВЗ — чёрный фон над «Ver. 1.64.000» (5, 585), от того же левого края, ниже троса (≈ 550 у правого конца строки).
fn place(game: GameKind) -> Place {
    match game {
        GameKind::PowerOfLaw => Place { left: 5, top: 554 },
        GameKind::KdrRemaster | GameKind::PreRemaster18 | GameKind::Unknown => {
            Place { left: 12, top: 515 }
        }
    }
}

/// Текст строки.
#[must_use]
pub fn text() -> String {
    format!(
        "{} · {}",
        options::links::version_line(),
        options::links::GITHUB_URL.trim_start_matches("https://")
    )
}

/// Прямоугольник строки на холсте у игры `game`.
#[must_use]
pub fn rect(font: &TextRenderer, game: GameKind) -> Rect {
    let place = place(game);
    let width = font.measure(&text(), PX);
    Rect::new(
        place.left - 1,
        place.top,
        place.left + width + 2,
        place.top + HEIGHT,
    )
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
    pub fn draw(&self, canvas: &mut Canvas, font: &TextRenderer, game: GameKind) {
        let rect = rect(font, game);
        let color = if self.hover { HOVER_COLOR } else { COLOR };
        font.draw_str(canvas, rect.l + 1, rect.t + 2, &text(), PX, color);
        if self.hover {
            // Подчёркивание — один логический пиксель высотой: на HD-холсте полоса в `scale` физических строк.
            let scale = canvas.scale.max(1) as i32;
            let y = (rect.t + HEIGHT - 1).clamp(0, canvas.logical_h() as i32 - 1);
            for py in y * scale..(y + 1) * scale {
                for px in rect.l.max(0) * scale..rect.r.min(canvas.logical_w() as i32) * scale {
                    if px >= 0 && px < canvas.w as i32 {
                        canvas.px[(py as u32 * canvas.w + px as u32) as usize] = color;
                    }
                }
            }
        }
    }

    /// Открыть страницу проекта; отказ системы — строка в журнал.
    pub fn open() {
        if let Err(error) = crate::core::browser::open_url(options::links::GITHUB_URL) {
            eprintln!("kdrport menu: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn font() -> TextRenderer {
        TextRenderer::from_bytes(skin_ui::text::BUNDLED_FONT)
    }

    const GAMES: [GameKind; 4] = [
        GameKind::KdrRemaster,
        GameKind::PowerOfLaw,
        GameKind::PreRemaster18,
        GameKind::Unknown,
    ];

    #[test]
    fn the_line_names_the_version_and_sits_bottom_left_on_each_menu() {
        assert!(text().contains(options::links::VERSION));
        assert!(text().contains("github.com/petrpopov/kdr"));
        // Строка с коммитом (сборка не с метки) — самая длинная.
        let long = format!(
            "KDRPort {} · github.com/petrpopov/kdr",
            options::links::format_version(options::links::VERSION, Some("abcdef0"), None)
        );
        let font = font();
        for game in GAMES {
            let rect = rect(&font, game);
            let place = place(game);
            assert!(rect.l >= 0 && rect.l < 20, "{game:?} {rect:?}");
            assert!(
                place.left + font.measure(&long, PX) < 600,
                "{game:?} {long}"
            );
            match game {
                // Между окошками левой панели (≈ 497) и плашкой версии / логотипом «Бука» (≈ 550).
                GameKind::KdrRemaster | GameKind::PreRemaster18 | GameKind::Unknown => {
                    assert!(rect.t >= 497 && rect.b <= 550, "{game:?} {rect:?}");
                }
                // Над «Ver. 1.64.000» (верх 585).
                GameKind::PowerOfLaw => assert!(rect.b < 585, "{rect:?}"),
            }
        }
    }

    #[test]
    fn a_click_fires_only_when_pressed_and_released_on_the_line() {
        let rect = rect(&font(), GameKind::PowerOfLaw);
        let inside = (rect.l + 2, rect.t + 2);
        let outside = (rect.r + 20, rect.t + 2);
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
        for game in GAMES {
            for hover in [false, true] {
                let rect = rect(&font, game);
                let mut canvas = Canvas::new(800, 600);
                canvas.fill(0xFF00_0000);
                let link = PortLink {
                    hover,
                    pressed: false,
                };
                link.draw(&mut canvas, &font, game);
                let lit = (0..canvas.h)
                    .flat_map(|y| (0..canvas.w).map(move |x| (x, y)))
                    .filter(|&(x, y)| canvas.get(x, y) != 0xFF00_0000)
                    .collect::<Vec<_>>();
                assert!(!lit.is_empty());
                let outside: Vec<_> = lit
                    .iter()
                    .filter(|&&(x, y)| !rect.contains(x as i32, y as i32))
                    .collect();
                assert!(outside.is_empty(), "{game:?} {rect:?} {outside:?}");
            }
        }
    }
}
