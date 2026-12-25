//! Таблицы настроек: строки-полосы с фоном через одну, тонкие разделители, заголовки групп и
//! колонка подписей, ширина которой следует за шириной окна.
use crate::theme;
use eframe::egui::{self, Color32, RichText, Stroke, Ui};

/// Ширина колонки подписей при доступной ширине `available`.
#[must_use]
pub fn label_width(available: f32) -> f32 {
    (available * theme::LABEL_SHARE).clamp(theme::LABEL_MIN, theme::LABEL_MAX)
}

/// Таблица: строки идут вплотную, фон каждой второй строки темнее, между строками тонкая линия.
pub struct Table {
    next: usize,
}

impl Table {
    #[must_use]
    pub fn new() -> Self {
        Self { next: 0 }
    }

    /// Заголовок группы строк: жирная подпись и линия цвета акцента; нумерация полос начинается заново.
    pub fn header(&mut self, ui: &mut Ui, title: &str) {
        if self.next > 0 {
            ui.add_space(12.0);
        }
        ui.add_space(2.0);
        ui.label(
            RichText::new(title)
                .strong()
                .size(theme::SIZE_TAB)
                .color(theme::TEXT),
        );
        let rect = ui.available_rect_before_wrap();
        ui.painter().hline(
            rect.x_range(),
            rect.top(),
            Stroke::new(1.5, theme::HEADER_LINE),
        );
        ui.add_space(2.0);
        self.next = 0;
    }

    /// Подписи колонок над строками (мелким тусклым текстом); `cells` — (ширина, подпись), последняя тянется.
    pub fn columns(&mut self, ui: &mut Ui, cells: &[(f32, &str)]) {
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(8, 2))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (width, title) in cells {
                        let text = RichText::new(*title).small().color(theme::MUTED);
                        if *width > 0.0 {
                            ui.allocate_ui_with_layout(
                                egui::vec2(*width, 16.0),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.set_min_width(*width);
                                    ui.add(egui::Label::new(text).truncate());
                                },
                            );
                        } else {
                            ui.label(text);
                        }
                    }
                });
            });
    }

    /// Прямоугольник строки нужен для перехода из поиска.
    pub fn row(&mut self, ui: &mut Ui, add: impl FnOnce(&mut Ui)) -> egui::Response {
        let fill = if self.next % 2 == 1 {
            theme::ROW_ALT
        } else {
            Color32::TRANSPARENT
        };
        self.next += 1;
        let spacing = ui.spacing().item_spacing.y;
        ui.spacing_mut().item_spacing.y = 0.0;
        let inner = egui::Frame::new()
            .fill(fill)
            .inner_margin(egui::Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = spacing.min(4.0);
                ui.set_width(ui.available_width());
                add(ui)
            });
        let rect = inner.response.rect;
        ui.painter().hline(
            rect.x_range(),
            rect.bottom(),
            Stroke::new(1.0, theme::ROW_LINE),
        );
        ui.spacing_mut().item_spacing.y = spacing;
        inner.response
    }
}

impl Default for Table {
    fn default() -> Self {
        Self::new()
    }
}

/// Ячейка подписи шириной `width`: текст переносится, а не обрезается. Возвращает ответ подписи
/// (щелчок по ней может переключать галку строки).
pub fn label_cell(ui: &mut Ui, width: f32, text: &str) -> egui::Response {
    ui.allocate_ui_with_layout(
        egui::vec2(width, theme::ROW_HEIGHT),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_width(width);
            ui.add(
                egui::Label::new(RichText::new(text).color(theme::TEXT))
                    .wrap()
                    .sense(egui::Sense::click()),
            )
        },
    )
    .inner
}

/// То же с значком опции порта ([`options::wiki::PORT_MARK`]) после подписи; подсказка значка объясняет его.
pub fn label_cell_marked(ui: &mut Ui, width: f32, text: &str) -> egui::Response {
    ui.allocate_ui_with_layout(
        egui::vec2(width, theme::ROW_HEIGHT),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_width(width);
            ui.spacing_mut().item_spacing.x = 6.0;
            let mut job = egui::text::LayoutJob::default();
            job.append(
                text,
                0.0,
                egui::TextFormat {
                    font_id: egui::TextStyle::Body.resolve(ui.style()),
                    color: theme::TEXT,
                    ..Default::default()
                },
            );
            job.append(
                options::wiki::PORT_MARK,
                6.0,
                egui::TextFormat {
                    font_id: egui::TextStyle::Small.resolve(ui.style()),
                    color: theme::ACCENT,
                    ..Default::default()
                },
            );
            ui.add(egui::Label::new(job).wrap().sense(egui::Sense::click()))
                .on_hover_text("Добавлено портом: в оригинальной игре этой настройки нет.")
        },
    )
    .inner
}

/// Подсказка под строкой: мелкий светло-серый текст во всю ширину.
pub fn hint(ui: &mut Ui, text: &str) {
    if !text.is_empty() {
        ui.add(egui::Label::new(RichText::new(text).weak().small()).wrap());
    }
}
