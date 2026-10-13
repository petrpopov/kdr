//! Раздел «Клавиши» страницы «Управление»: действия реестра ([`options::keymap`]), переназначение захватом клавиши, предупреждение о спорах.
//!
//! Захват берёт ФИЗИЧЕСКУЮ клавишу (`physical_key`): игра читает положение клавиши, а не букву раскладки. egui не различает цифровую панель и основной ряд, поэтому клавиши панели (`Num +`, `Num Enter`, …) назначаются из списка.
use super::rows::{self, Table};
use super::OptionsApp;
use crate::theme;
use eframe::egui::{self, Key, RichText};
use options::keymap::{self, ActionDef, Section, KEY_NAMES};

/// Физическая клавиша egui → имя реестра. `None` — клавиша не назначаемая (модификаторы, `Esc`, медиа).
#[must_use]
pub fn key_name(key: Key) -> Option<&'static str> {
    Some(match key {
        Key::A => "KeyA",
        Key::B => "KeyB",
        Key::C => "KeyC",
        Key::D => "KeyD",
        Key::E => "KeyE",
        Key::F => "KeyF",
        Key::G => "KeyG",
        Key::H => "KeyH",
        Key::I => "KeyI",
        Key::J => "KeyJ",
        Key::K => "KeyK",
        Key::L => "KeyL",
        Key::M => "KeyM",
        Key::N => "KeyN",
        Key::O => "KeyO",
        Key::P => "KeyP",
        Key::Q => "KeyQ",
        Key::R => "KeyR",
        Key::S => "KeyS",
        Key::T => "KeyT",
        Key::U => "KeyU",
        Key::V => "KeyV",
        Key::W => "KeyW",
        Key::X => "KeyX",
        Key::Y => "KeyY",
        Key::Z => "KeyZ",
        Key::Num0 => "Digit0",
        Key::Num1 => "Digit1",
        Key::Num2 => "Digit2",
        Key::Num3 => "Digit3",
        Key::Num4 => "Digit4",
        Key::Num5 => "Digit5",
        Key::Num6 => "Digit6",
        Key::Num7 => "Digit7",
        Key::Num8 => "Digit8",
        Key::Num9 => "Digit9",
        Key::F1 => "F1",
        Key::F2 => "F2",
        Key::F3 => "F3",
        Key::F4 => "F4",
        Key::F5 => "F5",
        Key::F6 => "F6",
        Key::F7 => "F7",
        Key::F8 => "F8",
        Key::F9 => "F9",
        Key::F10 => "F10",
        Key::F11 => "F11",
        Key::F12 => "F12",
        Key::ArrowUp => "ArrowUp",
        Key::ArrowDown => "ArrowDown",
        Key::ArrowLeft => "ArrowLeft",
        Key::ArrowRight => "ArrowRight",
        Key::PageUp => "PageUp",
        Key::PageDown => "PageDown",
        Key::Home => "Home",
        Key::End => "End",
        Key::Insert => "Insert",
        Key::Delete => "Delete",
        Key::Backspace => "Backspace",
        Key::Tab => "Tab",
        Key::Enter => "Enter",
        Key::Space => "Space",
        Key::Minus => "Minus",
        Key::Equals => "Equal",
        Key::OpenBracket => "BracketLeft",
        Key::CloseBracket => "BracketRight",
        Key::Backslash => "Backslash",
        Key::Semicolon => "Semicolon",
        Key::Quote => "Quote",
        Key::Backtick => "Backquote",
        Key::Comma => "Comma",
        Key::Period => "Period",
        Key::Slash => "Slash",
        _ => return None,
    })
}

/// Результат разбора кадра при захвате.
#[derive(Debug, PartialEq, Eq)]
pub enum Captured {
    /// Ничего подходящего не нажато.
    Nothing,
    /// `Esc`: отмена захвата.
    Cancel,
    /// Нажата назначаемая клавиша.
    Key(&'static str),
}

/// Первая нажатая (не повтор) клавиша из событий кадра.
#[must_use]
pub fn captured_key(events: &[egui::Event]) -> Captured {
    for event in events {
        if let egui::Event::Key {
            key,
            physical_key,
            pressed: true,
            repeat: false,
            ..
        } = event
        {
            if *key == Key::Escape || *physical_key == Some(Key::Escape) {
                return Captured::Cancel;
            }
            if let Some(name) = physical_key.and_then(key_name).or_else(|| key_name(*key)) {
                return Captured::Key(name);
            }
        }
    }
    Captured::Nothing
}

/// Действия раздела, видимые в окне (продвинутые и заложенные — только при «Показать все опции»).
#[must_use]
pub fn section_defs(section: Section, show_all: bool) -> Vec<&'static ActionDef> {
    keymap::ACTIONS
        .iter()
        .filter(|def| def.section == section && (show_all || (!def.advanced && def.live)))
        .collect()
}

/// Подвкладки страницы клавиш: разделы реестра, в которых есть что показать.
#[must_use]
pub fn key_tabs(show_all: bool) -> Vec<Section> {
    Section::ALL
        .into_iter()
        .filter(|section| !section_defs(*section, show_all).is_empty())
        .collect()
}

impl OptionsApp {
    /// Снимает клавишу с ожидающего захвата, если игрок нажал её в этом кадре.
    fn poll_capture(&mut self, ctx: &egui::Context) {
        let Some((id, add)) = self.capturing else {
            return;
        };
        let captured = ctx.input(|input| captured_key(&input.events));
        match captured {
            Captured::Nothing => ctx.request_repaint(),
            Captured::Cancel => self.capturing = None,
            Captured::Key(name) => {
                self.assign(id, name, add);
                self.capturing = None;
            }
        }
    }

    /// Ставит клавишу действию: заменяет имеющиеся или добавляет к ним.
    pub(super) fn assign(&mut self, id: &'static str, name: &'static str, add: bool) {
        let mut keys: Vec<&str> = if add {
            self.keymap.keys(id).to_vec()
        } else {
            Vec::new()
        };
        keys.push(name);
        self.keymap.set(id, &keys);
    }

    pub(super) fn keys_section(&mut self, ui: &mut egui::Ui) {
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.heading("Клавиши");
            super::help_link(ui, &keys_help_url(), "клавиши");
        });
        rows::hint(
            ui,
            "«Назначить» — и нажмите клавишу (Esc — отмена), «+» — вторая клавиша, «Из списка» — клавиши цифровой панели. Esc, Shift, Ctrl и Alt не переназначаются.",
        );
        ui.add_space(6.0);
        self.poll_capture(&ui.ctx().clone());
        let tabs = key_tabs(self.show_all);
        if !tabs.contains(&self.keys_tab) {
            if let Some(first) = tabs.first() {
                self.keys_tab = *first;
            }
        }
        let conflicting: Vec<&'static str> = self
            .keymap
            .conflicts()
            .iter()
            .flat_map(|c| c.actions.iter().copied())
            .collect();
        ui.horizontal_wrapped(|ui| {
            for section in &tabs {
                let has_conflict = section_defs(*section, self.show_all)
                    .iter()
                    .any(|def| conflicting.contains(&def.id));
                let title = if has_conflict {
                    format!("{} ⚠", section.title())
                } else {
                    section.title().to_owned()
                };
                if ui
                    .selectable_label(
                        self.keys_tab == *section,
                        RichText::new(title).size(theme::SIZE_TAB - 1.5),
                    )
                    .clicked()
                {
                    self.keys_tab = *section;
                }
            }
        });
        ui.add_space(6.0);
        let layout = KeyLayout::for_width(ui.available_width() - 16.0, ui.spacing().item_spacing.x);
        let mut table = Table::new();
        if !layout.stacked {
            table.columns(
                ui,
                &[
                    (layout.name, "Действие"),
                    (theme::KEY_CELL_WIDTH, "Клавиши"),
                    (0.0, ""),
                ],
            );
        }
        for def in section_defs(self.keys_tab, self.show_all) {
            table.row(ui, |ui| self.key_row(ui, def, layout));
        }
        let conflicts = self.keymap.conflicts();
        if !conflicts.is_empty() {
            ui.add_space(8.0);
            ui.label(
                RichText::new(format!(
                    "Одна клавиша на двух действиях: {}. Сработает верхнее в списке.",
                    conflicts.len()
                ))
                .color(crate::theme::WARN),
            );
        }
    }

    /// Строка таблицы клавиш: действие и подсказка | клавиши | кнопки. Кнопки стоят в постоянных
    /// ячейках (пустая ячейка, если кнопка не нужна), поэтому колонки ровные во всех строках.
    fn key_row(&mut self, ui: &mut egui::Ui, def: &'static ActionDef, layout: KeyLayout) {
        let name_cell = |ui: &mut egui::Ui, this: &Self| {
            ui.label(def.label);
            rows::hint(ui, def.hint);
            if !def.live {
                ui.label(
                    RichText::new("Заложено на будущее: игра эту клавишу пока не читает.")
                        .color(crate::theme::MUTED)
                        .small(),
                );
            }
            for (key, other) in this.keymap.conflicts_of(def.id) {
                let other_label = keymap::find(other).map_or(other, |d| d.label);
                ui.label(
                    RichText::new(format!(
                        "{} занята ещё и действием «{other_label}»",
                        keymap::key_title(key)
                    ))
                    .color(crate::theme::WARN)
                    .small(),
                );
            }
        };
        if layout.stacked {
            name_cell(ui, self);
            ui.horizontal(|ui| self.key_controls(ui, def));
            return;
        }
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(layout.name, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(layout.name);
                    ui.add_space(4.0);
                    name_cell(ui, self);
                },
            );
            self.key_controls(ui, def);
        });
    }

    /// Клавиши действия и кнопки «Назначить», «+», «Из списка», «×», «↺».
    fn key_controls(&mut self, ui: &mut egui::Ui, def: &'static ActionDef) {
        let capturing_here = self.capturing.is_some_and(|(id, _)| id == def.id);
        ui.add_enabled_ui(def.live, |ui| {
            let keys = self.keymap.keys(def.id);
            let text = if capturing_here {
                "нажмите клавишу…".to_owned()
            } else if keys.is_empty() {
                "—".to_owned()
            } else {
                keys.iter()
                    .map(|k| keymap::key_title(k))
                    .collect::<Vec<_>>()
                    .join(" / ")
            };
            let color = if capturing_here {
                theme::ACCENT
            } else {
                theme::TEXT
            };
            egui::Frame::new()
                .fill(theme::KEY_FILL)
                .stroke(egui::Stroke::new(1.0, theme::ROW_LINE))
                .corner_radius(4.0)
                .inner_margin(egui::Margin::symmetric(6, 3))
                .show(ui, |ui| {
                    ui.set_width(theme::KEY_CELL_WIDTH - 12.0);
                    ui.add(
                        egui::Label::new(RichText::new(text).monospace().color(color)).truncate(),
                    );
                });
            if ui.button("Назначить").clicked() {
                self.capturing = Some((def.id, false));
            }
            if ui
                .add_sized(SMALL_CELL, egui::Button::new("+"))
                .on_hover_text("Добавить вторую клавишу")
                .clicked()
            {
                self.capturing = Some((def.id, true));
            }
            let mut picked: Option<&'static str> = None;
            egui::ComboBox::from_id_salt(("key_list", def.id))
                .selected_text("Из списка")
                .width(LIST_WIDTH)
                .show_ui(ui, |ui| {
                    for name in KEY_NAMES {
                        if ui
                            .selectable_label(false, keymap::key_title(name))
                            .clicked()
                        {
                            picked = Some(name);
                        }
                    }
                });
            if let Some(name) = picked {
                self.assign(def.id, name, false);
            }
            if self.keymap.keys(def.id).is_empty() {
                ui.allocate_exact_size(SMALL_CELL.into(), egui::Sense::hover());
            } else if ui
                .add_sized(SMALL_CELL, egui::Button::new("×"))
                .on_hover_text("Убрать клавишу")
                .clicked()
            {
                self.keymap.set(def.id, &[]);
            }
            if !self.keymap.is_default(def.id)
                && ui
                    .add_sized(SMALL_CELL, egui::Button::new("↺"))
                    .on_hover_text("Вернуть клавиши по умолчанию")
                    .clicked()
            {
                self.keymap.reset(def.id);
            }
        });
    }
}

/// Маленькие кнопки строки клавиш («+», «×», «↺»).
const SMALL_CELL: [f32; 2] = [28.0, 26.0];
/// Ширина списка «Из списка».
const LIST_WIDTH: f32 = 96.0;
/// Ширина кнопок строки клавиш вместе с ячейкой клавиш (без колонки действия).
const CONTROLS_WIDTH: f32 = theme::KEY_CELL_WIDTH + 104.0 + 3.0 * SMALL_CELL[0] + LIST_WIDTH + 30.0;

/// Раскладка таблицы клавиш под ширину страницы.
#[derive(Clone, Copy, Debug)]
struct KeyLayout {
    /// Ширина колонки «Действие».
    name: f32,
    /// Узко: действие и подсказка строкой выше, кнопки под ними.
    stacked: bool,
}

impl KeyLayout {
    fn for_width(width: f32, spacing: f32) -> Self {
        let name = width - CONTROLS_WIDTH - 6.0 * spacing;
        Self {
            name: name.max(0.0),
            stacked: name < 150.0,
        }
    }
}

/// Раздел «Клавиши» справки (`docs/wiki/input.md`, заголовок `## Клавиши`).
pub(super) fn keys_help_url() -> String {
    format!("{}#клавиши", super::wiki_page_url("input.md"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: Key, physical: Option<Key>, repeat: bool) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: physical,
            pressed: true,
            repeat,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// Имена, которые отдаёт захват, — те самые имена реестра: выдуманное имя тихо потерялось бы при чтении файла игрой.
    #[test]
    fn captured_names_are_registry_names() {
        for key in Key::ALL {
            if let Some(name) = key_name(*key) {
                assert!(keymap::known_key(name).is_some(), "{key:?} → {name}");
            }
        }
    }

    /// Подвкладки покрывают все видимые действия ровно по разу, пустых нет.
    #[test]
    fn key_tabs_partition_the_visible_actions() {
        for show_all in [false, true] {
            let tabs = key_tabs(show_all);
            assert!(tabs.len() >= 4, "{show_all}: {tabs:?}");
            let total: usize = tabs.iter().map(|t| section_defs(*t, show_all).len()).sum();
            let visible = keymap::ACTIONS
                .iter()
                .filter(|d| show_all || (!d.advanced && d.live))
                .count();
            assert_eq!(total, visible);
        }
    }

    #[test]
    fn capture_takes_the_physical_key_not_the_letter() {
        // Раскладка Dvorak: на физической `KeyS` напечатано `O` — игра читает физическую.
        let events = [press(Key::O, Some(Key::S), false)];
        assert_eq!(captured_key(&events), Captured::Key("KeyS"));
    }

    #[test]
    fn capture_ignores_repeats_and_cancels_on_escape() {
        assert_eq!(
            captured_key(&[press(Key::R, Some(Key::R), true)]),
            Captured::Nothing
        );
        assert_eq!(
            captured_key(&[press(Key::Escape, Some(Key::Escape), false)]),
            Captured::Cancel
        );
        assert_eq!(
            captured_key(&[press(Key::ShiftLeft, Some(Key::ShiftLeft), false)]),
            Captured::Nothing
        );
    }
}
