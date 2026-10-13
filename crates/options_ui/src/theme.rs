//! Оформление окна настроек: все размеры и цвета текста — здесь, а не россыпью по страницам.
//!
//! Размеры шрифтов ≈ на 18% крупнее стандартных egui, текст и подсказки светлее (на тёмном фоне
//! стандартные серые читались плохо).
use eframe::egui::{self, Color32, FontFamily, FontId, TextStyle};

/// Акцент (цвета логотипа игры).
pub const ACCENT: Color32 = Color32::from_rgb(214, 71, 160);
/// Основной текст и подписи контролов.
pub const TEXT: Color32 = Color32::from_rgb(236, 236, 240);
/// Подсказки под контролами и вторичный текст (раньше — тусклый серый).
pub const HINT: Color32 = Color32::from_rgb(196, 198, 208);
/// Предупреждения и «не применяется».
pub const WARN: Color32 = Color32::from_rgb(244, 192, 96);
/// Недоступное (устарело, заложено под будущее).
pub const MUTED: Color32 = Color32::from_rgb(170, 172, 182);

/// Размеры шрифта.
pub const SIZE_BODY: f32 = 15.0;
pub const SIZE_BUTTON: f32 = 15.0;
pub const SIZE_HEADING: f32 = 22.0;
pub const SIZE_SMALL: f32 = 13.5;
pub const SIZE_MONO: f32 = 14.5;
/// Подписи вкладок слева и подвкладок.
pub const SIZE_TAB: f32 = 17.5;

/// Высота строки с подписью/контролом.
pub const ROW_HEIGHT: f32 = 24.0;
/// Колонка подписей в таблицах настроек: доля ширины страницы и её границы.
pub const LABEL_SHARE: f32 = 0.4;
pub const LABEL_MIN: f32 = 170.0;
pub const LABEL_MAX: f32 = 330.0;
/// Колонка подписей редактора сейвов (там своя вёрстка).
pub const LABEL_WIDTH: f32 = 310.0;
/// Ширина ячейки клавиш в таблице «Управление».
pub const KEY_CELL_WIDTH: f32 = 160.0;
/// Ширина левой панели вкладок (две картинки игр рядом и список вкладок).
pub const SIDE_WIDTH: f32 = 184.0;

/// Таблицы: фон каждой второй строки, тонкий разделитель строк и линия под заголовком группы.
pub const ROW_ALT: Color32 = Color32::from_rgb(38, 39, 47);
pub const ROW_LINE: Color32 = Color32::from_rgb(56, 58, 68);
pub const HEADER_LINE: Color32 = Color32::from_rgb(110, 60, 98);
/// Заливка ячейки клавиш (как клавиша на клавиатуре).
pub const KEY_FILL: Color32 = Color32::from_rgb(30, 31, 38);

/// Ставит тему: тёмная, акцент логотипа, крупные яркие шрифты и контролы.
pub fn apply(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.selection.bg_fill = ACCENT;
    visuals.hyperlink_color = ACCENT;
    visuals.override_text_color = Some(TEXT);
    visuals.weak_text_color = Some(HINT);
    visuals.widgets.hovered.bg_stroke.color = ACCENT;
    visuals.widgets.active.bg_fill = ACCENT;
    // Контуры и заливка контролов светлее: галки, ползунки, поля и кнопки видны на тёмном фоне.
    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, Color32::from_rgb(130, 132, 146));
    visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(62, 64, 76);
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(70, 72, 86);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(80, 82, 98);
    visuals.widgets.noninteractive.fg_stroke.color = TEXT;
    visuals.extreme_bg_color = Color32::from_rgb(26, 27, 34);
    visuals.slider_trailing_fill = true;
    ctx.set_visuals_of(egui::Theme::Dark, visuals);
    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.global_style_mut(|style| {
        let prop = FontFamily::Proportional;
        style.text_styles = [
            (TextStyle::Small, FontId::new(SIZE_SMALL, prop.clone())),
            (TextStyle::Body, FontId::new(SIZE_BODY, prop.clone())),
            (TextStyle::Button, FontId::new(SIZE_BUTTON, prop.clone())),
            (TextStyle::Heading, FontId::new(SIZE_HEADING, prop)),
            (
                TextStyle::Monospace,
                FontId::new(SIZE_MONO, FontFamily::Monospace),
            ),
        ]
        .into();
        style.spacing.slider_width = 240.0;
        style.spacing.item_spacing = egui::vec2(10.0, 7.0);
        style.spacing.button_padding = egui::vec2(12.0, 6.0);
        style.spacing.interact_size.y = ROW_HEIGHT;
        style.spacing.icon_width = 20.0;
        style.spacing.icon_width_inner = 11.0;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Подсказки светлее прежнего серого и крупнее прежних размеров egui (9 pt «мелкого», 12.5 обычного).
    #[test]
    fn text_is_larger_and_brighter_than_egui_defaults() {
        let luma = |c: Color32| u32::from(c.r()) + u32::from(c.g()) + u32::from(c.b());
        let default_weak = egui::Visuals::dark().weak_text_color();
        assert!(luma(HINT) > luma(default_weak) + 60);
        assert!(luma(TEXT) > luma(HINT));
        const { assert!(SIZE_BODY >= 12.5 * 1.15 && SIZE_SMALL >= 10.0 * 1.15) };
    }

    #[test]
    fn apply_sets_the_text_styles() {
        let ctx = egui::Context::default();
        apply(&ctx);
        let style = ctx.global_style();
        assert_eq!(style.text_styles[&TextStyle::Body].size, SIZE_BODY);
        assert_eq!(style.text_styles[&TextStyle::Small].size, SIZE_SMALL);
        assert_eq!(style.visuals.weak_text_color(), HINT);
    }
}
