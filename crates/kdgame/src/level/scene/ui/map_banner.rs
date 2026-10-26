//! YOLO: надпись «Карта … загружена» вверху экрана после загрузки карты ({ОТСТ решение владельца},
//! у оригинала такого нет).
//!
//! Карты грузятся быстро, и экран загрузки с `LevelName` ([`crate::logic::levels::LevelTable`])
//! мелькает. Надпись повторяет то же имя: плашка по центру сверху, с отступом от края, держится
//! [`crate::core::config::YOLO_MAP_BANNER_SECONDS_KEY`] секунд, проявляется и гаснет плавно.
//! Отсчёт идёт с первого кадра интерфейса новой сцены, а не с конструктора: ролик или заставка
//! после загрузки время надписи не съедают. Оформление — по игре ([`BannerStyle::of`]), цвета взяты
//! из её же интерфейса. Только квады в интерфейсном кадре: мышь надпись не ловит.
use crate::core::game_dir::GameKind;
use crate::level::scene::tactical::yolo_on;
use crate::level::scene::*;
use std::time::Instant;

/// Гарнитура надписи: `msg_b` (18 пикселей строки) есть у всех трёх игр, «» в ней нарисованы.
pub(in crate::level::scene) const FONT: &str = "msg_b";
/// Отступ плашки от верхнего края, логические пиксели.
const TOP_MARGIN: i32 = 28;
/// Поля текста внутри плашки.
const PAD_X: i32 = 18;
const PAD_Y: i32 = 7;
/// Плавное появление и угасание, секунды (при короткой надписи — не больше трети её времени).
const FADE_IN: f32 = 0.25;
const FADE_OUT: f32 = 0.8;

/// Оформление надписи одной игры: `0x00RRGGBB`, у плашки ещё непрозрачность.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::level::scene) struct BannerStyle {
    /// Текст.
    pub(in crate::level::scene) text: u32,
    /// Заливка плашки и её непрозрачность.
    pub(in crate::level::scene) plate: u32,
    pub(in crate::level::scene) plate_alpha: f32,
    /// Рамка в один пиксель.
    pub(in crate::level::scene) frame: u32,
    /// Полоски над и под текстом внутри рамки (у ремастера и доремастера — как у кнопок меню).
    pub(in crate::level::scene) accent: Option<u32>,
}

impl BannerStyle {
    /// Оформление игры `game`.
    ///
    /// * ремастер: тёплый жёлтый `0xFFDD77` — цвет строки экрана загрузки (`mila_s`, `0xFFDD77`,
    ///   [`crate::shell::loading_screen::TITLE_FONT`]) на тёмно-красной плашке в красной рамке, как
    ///   кнопки главного меню и табличка «РЕМАСТЕР»;
    /// * доремастер: зелёный `0x00FF00` — цвет текста интерфейса `game.exe` 1.8 (строка версии,
    ///   `version_line::COLOR_1_8` оболочки меню) на той же красной плашке;
    /// * «Власть Закона»: светлая бирюза на тёмной стали, бирюзовая рамка — палитра её меню.
    #[must_use]
    pub(in crate::level::scene) fn of(game: GameKind) -> Self {
        match game {
            GameKind::PowerOfLaw => Self {
                text: 0x00C8_F4F4,
                plate: 0x0008_161C,
                plate_alpha: 0.82,
                frame: 0x005F_C8D0,
                accent: None,
            },
            GameKind::PreRemaster18 => Self {
                text: 0x0000_FF00,
                plate: 0x0016_0403,
                plate_alpha: 0.82,
                frame: 0x00A0_2018,
                accent: Some(0x005A_1008),
            },
            GameKind::KdrRemaster | GameKind::Unknown => Self {
                text: crate::shell::loading_screen::TITLE_COLOR,
                plate: 0x001E_0604,
                plate_alpha: 0.82,
                frame: 0x00C8_2C1E,
                accent: Some(0x0070_1A0E),
            },
        }
    }
}

/// Состояние надписи на сцене.
#[derive(Debug, Default)]
pub(in crate::level::scene) struct MapBanner {
    /// Готовая строка (имя карты читается один раз).
    text: Option<String>,
    /// Первый кадр показа.
    shown_at: Option<Instant>,
    /// Надпись показана и погасла (или галка была выключена при заходе) — больше не рисуется.
    done: bool,
}

impl MapBanner {
    /// Строка, которая сейчас на экране (отсчёт пошёл и не кончился); `None` — надписи нет.
    #[must_use]
    #[cfg(test)]
    pub(in crate::level::scene) fn shown_text(&self) -> Option<&str> {
        if self.done || self.shown_at.is_none() {
            return None;
        }
        self.text.as_deref()
    }

    /// Показать надпись ещё раз с начала (консольная команда `map`).
    pub(in crate::level::scene) fn replay(&mut self) {
        self.shown_at = None;
        self.done = false;
    }
}

/// Строка надписи для имени карты `title`.
#[must_use]
pub(in crate::level::scene) fn banner_text(title: &str) -> String {
    format!("Карта «{title}» загружена")
}

/// Сколько секунд держится надпись: настройка, зажатая в [`crate::core::config::MAP_BANNER_SECONDS_RANGE`].
#[must_use]
fn banner_seconds() -> f32 {
    let range = crate::core::config::MAP_BANNER_SECONDS_RANGE;
    crate::core::config::registry_int(crate::core::config::YOLO_MAP_BANNER_SECONDS_KEY)
        .clamp(*range.start(), *range.end()) as f32
}

/// Непрозрачность надписи через `elapsed` секунд из `total`: проявление, полка, угасание; `0` — погасла.
#[must_use]
pub(in crate::level::scene) fn banner_alpha(elapsed: f32, total: f32) -> f32 {
    if elapsed >= total || total <= 0.0 {
        return 0.0;
    }
    let fade_in = FADE_IN.min(total / 3.0);
    let fade_out = FADE_OUT.min(total / 3.0);
    let rising = if fade_in > 0.0 {
        elapsed / fade_in
    } else {
        1.0
    };
    let falling = if fade_out > 0.0 {
        (total - elapsed) / fade_out
    } else {
        1.0
    };
    rising.min(falling).clamp(0.0, 1.0)
}

/// `0x00RRGGBB` с непрозрачностью `alpha`.
fn rgba(rgb: u32, alpha: f32) -> [f32; 4] {
    let mut color = crate::level::ui::text_color(rgb);
    color[3] = alpha;
    color
}

impl GameScene {
    /// Имя текущей карты для игрока: `LevelName` из `levels.txt` (с `locale2`), как на экране загрузки; нет строки — служебное имя.
    #[must_use]
    pub(in crate::level::scene) fn map_title(&self) -> String {
        super::super::level_exit::cached_level_table(&self.level.assets)
            .and_then(|table| {
                table
                    .get(&self.level.name)
                    .map(|entry| entry.display_name.trim().to_owned())
            })
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| self.level.name.clone())
    }

    /// Кадр интерфейса: завести отсчёт надписи, догрузить гарнитуру и строку, погасить по времени.
    pub(in crate::level::scene) fn prepare_map_banner(&mut self) {
        if self.ui.map_banner.done {
            return;
        }
        // Галка выключена при заходе — на этой карте надписи не будет, даже если включить позже.
        if !yolo_on(crate::core::config::YOLO_MAP_BANNER_KEY) {
            self.ui.map_banner.done = true;
            return;
        }
        self.ensure_font(FONT);
        if self.ui.map_banner.text.is_none() {
            let text = banner_text(&self.map_title());
            eprintln!("kdrport level {}: YOLO надпись «{text}»", self.level.name);
            self.ui.map_banner.text = Some(text);
        }
        let now = Instant::now();
        let shown_at = *self.ui.map_banner.shown_at.get_or_insert(now);
        if now.saturating_duration_since(shown_at).as_secs_f32() >= banner_seconds() {
            self.ui.map_banner.done = true;
        }
    }

    /// Надпись поверх интерфейса: по центру, [`TOP_MARGIN`] от верха.
    pub(in crate::level::scene) fn draw_map_banner(
        &self,
        builder: &mut crate::level::ui::UiBuilder<'_>,
        width: i32,
        clip: crate::level::ui::Rect,
    ) {
        let banner = &self.ui.map_banner;
        let (Some(text), Some(shown_at)) = (banner.text.as_deref(), banner.shown_at) else {
            return;
        };
        if banner.done || width <= 0 {
            return;
        }
        let alpha = banner_alpha(shown_at.elapsed().as_secs_f32(), banner_seconds());
        if alpha <= 0.0 {
            return;
        }
        self.draw_banner_plate(builder, text, width, TOP_MARGIN, alpha, clip);
    }

    /// Высота плашки надписи; `0`, пока гарнитура не загружена.
    #[must_use]
    pub(in crate::level::scene) fn banner_plate_height(&self) -> i32 {
        self.ui
            .resources
            .font(FONT)
            .map_or(0, |face| (face.font.line_height as i32).max(1) + PAD_Y * 2)
    }

    /// Плашка надписи в оформлении игры ([`BannerStyle::of`]) по центру ширины `width`, верх — `top`; её же рисует промотка катсцены.
    pub(in crate::level::scene) fn draw_banner_plate(
        &self,
        builder: &mut crate::level::ui::UiBuilder<'_>,
        text: &str,
        width: i32,
        top: i32,
        alpha: f32,
        clip: crate::level::ui::Rect,
    ) {
        let Some(face) = self.ui.resources.font(FONT) else {
            return;
        };
        let style = BannerStyle::of(self.level.assets.game());
        let text_w = face.font.measure(text);
        let line_h = (face.font.line_height as i32).max(1);
        let plate_w = text_w + PAD_X * 2;
        let plate_h = line_h + PAD_Y * 2;
        let left = (width - plate_w) / 2;
        let (right, bottom) = (left + plate_w, top + plate_h);
        builder.fill(
            rgba(style.plate, style.plate_alpha * alpha),
            [left, top, right, bottom],
            clip,
        );
        let frame = rgba(style.frame, alpha);
        builder.fill(frame, [left, top, right, top + 1], clip);
        builder.fill(frame, [left, bottom - 1, right, bottom], clip);
        builder.fill(frame, [left, top, left + 1, bottom], clip);
        builder.fill(frame, [right - 1, top, right, bottom], clip);
        if let Some(accent) = style.accent {
            let accent = rgba(accent, alpha);
            builder.fill(accent, [left + 3, top + 3, right - 3, top + 4], clip);
            builder.fill(accent, [left + 3, bottom - 4, right - 3, bottom - 3], clip);
        }
        let x = left + PAD_X;
        let y = top + PAD_Y;
        builder.line(FONT, text, x + 1, y + 1, [0.0, 0.0, 0.0, 0.7 * alpha], clip);
        builder.line(FONT, text, x, y, rgba(style.text, alpha), clip);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_banner_fades_in_holds_and_fades_out() {
        assert_eq!(banner_alpha(0.0, 4.0), 0.0);
        assert!((banner_alpha(0.125, 4.0) - 0.5).abs() < 1e-6);
        assert_eq!(banner_alpha(2.0, 4.0), 1.0);
        assert!((banner_alpha(3.6, 4.0) - 0.5).abs() < 1e-6);
        assert_eq!(banner_alpha(4.0, 4.0), 0.0);
        // Одна секунда: проявление и угасание не длиннее трети.
        assert_eq!(banner_alpha(0.5, 1.0), 1.0);
    }

    #[test]
    fn every_game_has_its_own_look() {
        let kdr = BannerStyle::of(GameKind::KdrRemaster);
        let pc18 = BannerStyle::of(GameKind::PreRemaster18);
        let vz = BannerStyle::of(GameKind::PowerOfLaw);
        // Три игры различимы по цвету надписи; неизвестная игра выглядит как ремастер.
        assert_ne!(pc18.text, kdr.text);
        assert_ne!(vz.text, kdr.text);
        assert_ne!(vz.text, pc18.text);
        assert_ne!(vz.frame, kdr.frame);
        assert_eq!(BannerStyle::of(GameKind::Unknown), kdr);
    }
}
