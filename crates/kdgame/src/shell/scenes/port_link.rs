//! Строка «KDRPort <версия> · github.com/petrpopov/kdr» на главном меню: щелчок открывает страницу проекта в браузере. {ОТСТ добавка порта}: у оригинала ссылки нет, форма `MainMenu.txt` не меняется — строка рисуется поверх холста 800×600. Место своё у каждой игры ([`place`]): у ремастера и ВЗ — слева внизу над номером версии (просьба владельца 2026-10-18), у доремастера там логотип «Бука» — справа над строкой авторских прав.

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

/// Место строки на фоне меню игры (холст 800×600; подобрано по картинкам фона).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Place {
    /// Левый край (или правый при `right_aligned`).
    x: i32,
    /// Верх первой строчки.
    top: i32,
    right_aligned: bool,
    /// Версия и адрес двумя строчками: у ремастера свободная полоса слева узкая (≈ 110 пикселей).
    two_lines: bool,
}

/// Место строки для игры `game`:
/// * ремастер — тёмная полоса левой панели между нижней рамкой окошек (≈ 497) и плашкой «ver. 2.04» (≈ 550), двумя строчками;
/// * ВЗ — чёрный фон над «Ver. 1.64.000» (5, 585), одной строчкой от того же левого края;
/// * доремастер — слева логотип «Бука» и зелёная строка версии, поэтому справа над строкой авторских прав (как было).
fn place(game: GameKind) -> Place {
    match game {
        GameKind::PowerOfLaw => Place {
            x: 5,
            top: 566,
            right_aligned: false,
            two_lines: false,
        },
        GameKind::PreRemaster18 => Place {
            x: 615,
            top: 537,
            right_aligned: true,
            two_lines: false,
        },
        GameKind::KdrRemaster | GameKind::Unknown => Place {
            x: 12,
            top: 506,
            right_aligned: false,
            two_lines: true,
        },
    }
}

/// Адрес страницы проекта без схемы.
fn url() -> &'static str {
    options::links::GITHUB_URL.trim_start_matches("https://")
}

/// Текст строки одной строчкой.
#[must_use]
pub fn text() -> String {
    format!("{} · {}", options::links::version_line(), url())
}

/// Строчки, как они рисуются у игры `game`.
fn lines(game: GameKind) -> Vec<String> {
    if place(game).two_lines {
        vec![options::links::version_line(), url().to_owned()]
    } else {
        vec![text()]
    }
}

/// Прямоугольник строки на холсте у игры `game` (все строчки вместе — щёлкается целиком).
#[must_use]
pub fn rect(font: &TextRenderer, game: GameKind) -> Rect {
    let place = place(game);
    let lines = lines(game);
    let width = lines.iter().map(|l| font.measure(l, PX)).max().unwrap_or(0);
    let bottom = place.top + HEIGHT * lines.len() as i32;
    if place.right_aligned {
        Rect::new(place.x - width - 1, place.top, place.x + 2, bottom)
    } else {
        Rect::new(place.x - 1, place.top, place.x + width + 2, bottom)
    }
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
        let place = place(game);
        let color = if self.hover { HOVER_COLOR } else { COLOR };
        for (row, line) in lines(game).iter().enumerate() {
            let top = place.top + HEIGHT * row as i32;
            let width = font.measure(line, PX);
            let left = if place.right_aligned {
                place.x - width
            } else {
                place.x
            };
            font.draw_str(canvas, left, top + 2, line, PX, color);
            if self.hover {
                let y = (top + HEIGHT - 1).clamp(0, canvas.h as i32 - 1) as u32;
                for x in left.max(0)..(left + width + 1).min(canvas.w as i32) {
                    canvas.px[(y * canvas.w + x as u32) as usize] = color;
                }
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

    const GAMES: [GameKind; 4] = [
        GameKind::KdrRemaster,
        GameKind::PowerOfLaw,
        GameKind::PreRemaster18,
        GameKind::Unknown,
    ];

    #[test]
    fn the_line_names_the_version_and_fits_its_free_spot_on_each_menu() {
        assert!(text().contains(options::links::VERSION));
        assert!(text().contains("github.com/petrpopov/kdr"));
        // Строка с коммитом (сборка не с метки) — самая длинная версия.
        let long = format!(
            "KDRPort {}",
            options::links::format_version(options::links::VERSION, Some("abcdef0"), None)
        );
        let font = font();
        for game in GAMES {
            let rect = rect(&font, game);
            assert!(
                rect.l >= 0 && rect.r <= 800 && rect.b <= 600,
                "{game:?} {rect:?}"
            );
            match game {
                // Левая панель ремастера: между рамкой окошек и плашкой «ver. 2.04», уже ≈ 190 пикселей.
                GameKind::KdrRemaster | GameKind::Unknown => {
                    assert!(rect.t >= 497 && rect.b <= 550, "{game:?} {rect:?}");
                    assert!(12 + font.measure(&long, PX) < 190, "{long}");
                    assert!(12 + font.measure(url(), PX) < 190);
                }
                // Над «Ver. 1.64.000» (верх 585), от того же левого края.
                GameKind::PowerOfLaw => assert!(rect.l <= 5 && rect.b <= 585, "{rect:?}"),
                // Справа в нижней тёмной панели (≈ 130..615), слева логотип «Бука».
                GameKind::PreRemaster18 => {
                    assert!(rect.r <= 618 && rect.l > 130, "{rect:?}");
                    assert!(615 - font.measure(&format!("{long} · {}", url()), PX) > 130);
                }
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
