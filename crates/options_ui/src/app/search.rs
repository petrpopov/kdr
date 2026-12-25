//! Поиск по тем же строкам, которые доступны на вкладках. Поиск не меняет настройки.
use super::{keys_page, OptionsApp, Tab};
use crate::theme;
use eframe::egui::{self, Key};
use options::catalog::{self, Group, Level};
use options::keymap::{self, Section};

mod english;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Target {
    Option(&'static str),
    Key(&'static str),
    Flag(&'static str),
    WindowSize,
    Mod,
}

struct Hit {
    target: Target,
    tab: Tab,
    section: Option<Section>,
    label: &'static str,
    key: String,
}

struct Reveal {
    target: Target,
    start: Option<f64>,
}

#[derive(Default)]
pub(super) struct Search {
    query: String,
    open: bool,
    selected: usize,
    pub(super) reveal_tab: bool,
    reveal: Option<Reveal>,
}

// Знаки в именах параметров не обязательны: «ui scale», «ui.scale» и «ui_scale».
fn normalize(s: &str) -> String {
    s.to_lowercase()
        .replace('ё', "е")
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

impl OptionsApp {
    fn matches(&self) -> Vec<Hit> {
        let q = normalize(&self.search.query);
        if q.is_empty() {
            return Vec::new();
        }
        let mut results = Vec::new();
        let mut consider = |hit: Hit, hint: &str, extra: &str| {
            let key = normalize(&hit.key);
            let name = normalize(hit.label);
            let english = normalize(english::aliases(&hit.key));
            let primary = format!("{name} {english} {key} {}", normalize(extra));
            let score = if key == q || name == q || english == q {
                0
            } else if name.starts_with(&q) || english.starts_with(&q) || key.starts_with(&q) {
                1
            } else if primary.contains(&q) {
                2
            } else if q.split_whitespace().all(|word| primary.contains(word)) {
                3
            } else {
                let secondary = normalize(&format!("{} {}", hit.tab.title(), hint));
                if !q
                    .split_whitespace()
                    .all(|word| primary.contains(word) || secondary.contains(word))
                {
                    return;
                }
                4
            };
            results.push((score, hit));
        };
        for d in catalog::OPTIONS {
            if d.group == Group::Legacy || (!self.show_all && d.level != Level::Basic) {
                continue;
            }
            consider(
                Hit {
                    target: Target::Option(d.key),
                    tab: Tab::Group(d.group),
                    section: None,
                    label: d.label,
                    key: d.key.into(),
                },
                d.hint,
                catalog::section(d.key),
            );
        }
        for section in keys_page::key_tabs(self.show_all) {
            for d in keys_page::section_defs(section, self.show_all) {
                let keys = self.keymap.binding_title(d, cfg!(target_os = "macos"));
                consider(
                    Hit {
                        target: Target::Key(d.id),
                        tab: Tab::Group(Group::Input),
                        section: Some(section),
                        label: d.label,
                        key: format!("{}{id}", keymap::KEY_PREFIX, id = d.id),
                    },
                    d.hint,
                    &format!("{} {keys}", section.title()),
                );
            }
        }
        for flag in catalog::LAUNCH_FLAGS {
            if self.show_all || flag.level == Level::Basic {
                consider(
                    Hit {
                        target: Target::Flag(flag.id),
                        tab: Tab::Launch,
                        section: None,
                        label: flag.label,
                        key: flag.arg.into(),
                    },
                    flag.hint,
                    flag.id,
                );
            }
        }
        consider(
            Hit {
                target: Target::WindowSize,
                tab: Tab::Group(Group::Video),
                section: None,
                label: "Размер окна",
                key: "port.window.width / height".into(),
            },
            "Разрешение экрана",
            "разрешение экрана window size screen resolution",
        );
        consider(
            Hit {
                target: Target::Mod,
                tab: Tab::Mods,
                section: None,
                label: "Модификация",
                key: "game.mod".into(),
            },
            "Модификации",
            "mods modification",
        );
        results.sort_by_key(|(score, _)| *score);
        results.into_iter().map(|(_, hit)| hit).collect()
    }

    fn jump(&mut self, hit: &Hit) {
        self.tab = hit.tab;
        self.capturing = None;
        if let Some(section) = hit.section {
            self.keys_tab = section;
        }
        self.search = Search {
            reveal_tab: true,
            reveal: Some(Reveal {
                target: hit.target,
                start: None,
            }),
            ..Search::default()
        };
    }

    pub(super) fn search_bar(&mut self, ui: &mut egui::Ui) {
        let id = egui::Id::new("settings-search");
        let ctx = ui.ctx().clone();
        if self.capturing.is_none()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::F))
        {
            ctx.memory_mut(|m| m.request_focus(id));
            if let Some(mut state) = egui::TextEdit::load_state(&ctx, id) {
                use egui::text::{CCursor, CCursorRange};
                state.cursor.set_char_range(Some(CCursorRange::two(
                    CCursor::new(0),
                    CCursor::new(self.search.query.chars().count()),
                )));
                state.store(&ctx, id);
            }
            self.search.open = true;
        }
        let focused = ctx.memory(|m| m.has_focus(id));
        if focused {
            self.capturing = None;
        }
        let key = |k| ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
        let active = focused && self.search.open && !self.search.query.is_empty();
        let down = active && key(Key::ArrowDown);
        let up = active && key(Key::ArrowUp);
        let enter = active && key(Key::Enter);
        let esc = focused && key(Key::Escape);
        let width = (ui.available_width() * 0.49).clamp(170.0, 352.0);
        let field = ui
            .horizontal(|ui| {
                ui.heading(self.tab.title());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let shortcut = if cfg!(target_os = "macos") {
                        "⌘F"
                    } else {
                        "Ctrl+F"
                    };
                    ui.add(
                        egui::TextEdit::singleline(&mut self.search.query)
                            .id(id)
                            .hint_text(format!("Поиск настроек    {shortcut}"))
                            .desired_width(width.min(ui.available_width() - 22.0))
                            .margin(egui::Margin::symmetric(10, 6)),
                    )
                })
                .inner
            })
            .inner;
        if esc {
            field.surrender_focus();
            self.search = Search::default();
            return;
        }
        if field.changed() || field.clicked() || field.gained_focus() {
            self.capturing = None;
            self.search.open = true;
            self.search.selected = 0;
        }
        if !self.search.open || self.search.query.trim().is_empty() {
            return;
        }
        let hits = self.matches();
        let n = hits.len();
        if n > 0 {
            self.search.selected =
                (self.search.selected + n + usize::from(down) - usize::from(up)) % n;
        }
        let mut choose = enter.then_some(self.search.selected);
        let mut open = true;
        let popup = egui::Popup::from_response(&field)
            .align(egui::emath::RectAlign::BOTTOM_END)
            .gap(4.0)
            .width(
                (field.rect.width() + 108.0)
                    .max(400.0)
                    .min(ctx.content_rect().width() - 24.0),
            )
            .open_bool(&mut open)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                if n == 0 {
                    ui.label("Ничего не найдено");
                    return;
                }
                egui::ScrollArea::vertical()
                    .id_salt("suggestions")
                    .max_height(310.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        for (i, hit) in hits.iter().enumerate() {
                            let selected = i == self.search.selected;
                            let row = suggestion(ui, hit, selected);
                            if selected && (up || down || field.changed()) {
                                row.scroll_to_me(Some(egui::Align::Center));
                            }
                            if row.clicked() {
                                choose = Some(i);
                            }
                        }
                    });
            });
        if let Some(hit) = choose.and_then(|i| hits.get(i)) {
            field.surrender_focus();
            self.jump(hit);
            ctx.request_repaint();
        } else if !open && !field.clicked() {
            self.search.open = false;
        } else if popup.is_some_and(|p| p.response.contains_pointer())
            && ctx.input(|i| i.pointer.any_pressed())
        {
            field.request_focus();
        }
    }
}

fn suggestion(ui: &mut egui::Ui, hit: &Hit, selected: bool) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 47.0), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let paint = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        if selected || response.hovered() {
            paint.rect_filled(
                rect,
                4,
                if response.hovered() {
                    ui.visuals().widgets.hovered.weak_bg_fill
                } else {
                    theme::ACCENT.gamma_multiply(0.27)
                },
            );
        }
        if selected {
            paint.rect_filled(
                egui::Rect::from_min_size(rect.min, egui::vec2(3.0, rect.height())),
                2,
                theme::ACCENT,
            );
        }
        let tab = hit.section.map_or_else(
            || hit.tab.title().to_owned(),
            |s| format!("{} › {}", hit.tab.title(), s.title()),
        );
        let meta = format!("{tab}   ·   {}", hit.key);
        for (text, style, y, color) in [
            (hit.label, egui::TextStyle::Button, 4.0, theme::TEXT),
            (meta.as_str(), egui::TextStyle::Small, 25.0, theme::HINT),
        ] {
            paint.text(
                rect.min + egui::vec2(11.0, y),
                egui::Align2::LEFT_TOP,
                text,
                style.resolve(ui.style()),
                color,
            );
        }
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

impl Search {
    pub(super) fn mark(&mut self, ui: &egui::Ui, target: Target, row: &egui::Response) {
        let Some(reveal) = &mut self.reveal else {
            return;
        };
        if reveal.target != target {
            return;
        }
        let now = ui.input(|i| i.time);
        if reveal.start.is_none() {
            row.scroll_to_me(Some(egui::Align::Center));
            reveal.start = Some(now);
        }
        let t = (now - reveal.start.unwrap_or(now)) as f32;
        if t >= 2.4 {
            self.reveal = None;
            return;
        }
        let pulse = (std::f32::consts::PI * t / 0.8).sin().powi(2);
        let rect = row.rect.shrink(1.0);
        let paint = ui.painter();
        paint.rect_filled(rect, 4, theme::ACCENT.gamma_multiply(0.16 * pulse));
        paint.rect_stroke(
            rect,
            4,
            egui::Stroke::new(1.6, theme::ACCENT.gamma_multiply(0.84 * pulse)),
            egui::StrokeKind::Inside,
        );
        ui.ctx().request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::app;
    use super::*;

    #[test]
    fn ranking_recognizes_titles_aliases_keys_and_visible_bindings() {
        let (mut app, _) = app("search-ranking", false);
        for (text, expected) in [
            ("ГРОМКОСТЬ МУЗ", Target::Option("game.sound.musicvol")),
            ("music volume", Target::Option("game.sound.musicvol")),
            ("volume music", Target::Option("game.sound.musicvol")),
            (
                "SENSITIVITY mouse",
                Target::Option("system.input.sensitivity"),
            ),
            ("port.ui.scale", Target::Option("port.ui.scale")),
            ("port window height", Target::Option("port.window.height")),
            ("разрешение", Target::WindowSize),
            ("quick save", Target::Key("quick_save")),
            ("F5", Target::Key("quick_save")),
            ("-nointro", Target::Flag("nointro")),
            ("skip movies", Target::Flag("nofilms")),
            ("game.mod", Target::Mod),
        ] {
            app.search.query = text.to_owned();
            assert_eq!(
                app.matches().first().map(|h| h.target),
                Some(expected),
                "{text}"
            );
        }
        app.search.query = "-notriggers".into();
        assert!(app.matches().is_empty());
        app.show_all = true;
        assert_eq!(app.matches()[0].target, Target::Flag("notriggers"));
        app.search.query = "   ".into();
        assert!(app.matches().is_empty());
    }
}
