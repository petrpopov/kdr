//! Вкладка «Сейвы»: слева (две трети ширины) JSON выбранной секции с подсветкой и показом ошибок
//! разбора, справа описание ключа под текстовым курсором (курсор двигается мышью или клавишами) или,
//! по переключателю, та же секция формой. Всё состояние и правила — в [`crate::saves`], здесь
//! только рисование.
use crate::saves::convert::{self, ConvertReport};
use crate::saves::cursor_path;
use crate::saves::editor::{CatalogState, Editor, TextError};
use crate::saves::highlight::{self, Kind};
use crate::saves::hints;
use crate::saves::items::{self, Catalog, Entry, Group, Table};
use crate::saves::sections::{self, Mode, Section};
use crate::theme;
use eframe::egui::{self, Color32, RichText};
use serde_json::Value;
use std::collections::HashSet;
use std::path::PathBuf;

/// Сколько элементов длинного списка рисует форма (остальное правится в JSON).
const LIST_LIMIT: usize = 60;

const KEY_COLOR: Color32 = Color32::from_rgb(130, 200, 255);
const TEXT_COLOR: Color32 = Color32::from_rgb(150, 220, 150);
const NUMBER_COLOR: Color32 = Color32::from_rgb(240, 190, 110);
const WORD_COLOR: Color32 = Color32::from_rgb(214, 130, 200);
const ERROR_BACK: Color32 = Color32::from_rgb(110, 36, 44);

/// Что вводится в блоке «добавить предмет».
struct AddItem {
    table: Table,
    group: Group,
    filter: String,
    name: String,
    count: i32,
    money: i32,
    key: String,
    variant: &'static str,
}

impl Default for AddItem {
    fn default() -> Self {
        Self {
            table: Table::Weapons,
            group: Group::Backpack,
            filter: String::new(),
            name: String::new(),
            count: 30,
            money: 100,
            key: String::new(),
            variant: "Implant",
        }
    }
}

/// Состояние конвертера «.sav ремастера -> JSON».
#[derive(Default)]
pub struct ConvertState {
    /// Сейвы оригинала каталога `saves`.
    pub files: Vec<PathBuf>,
    pub selected: Option<usize>,
    /// Конвертация идёт в фоне: окно не ждёт.
    pub running: Option<std::sync::mpsc::Receiver<Result<ConvertReport, String>>>,
    /// Итог последней конвертации.
    pub last: Option<Result<ConvertReport, String>>,
    /// Список уже читался.
    pub listed: bool,
}

/// Что показывает правая часть вкладки.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RightPane {
    /// Описание ключа под курсором текста.
    #[default]
    Describe,
    /// Секция формой (там же добавление предметов из каталога).
    Form,
}

/// Доля ширины под текст JSON.
const JSON_SHARE: f32 = 0.68;

pub struct SavesPage {
    pub editor: Editor,
    pub right: RightPane,
    /// Путь ключа под курсором текста (`None` — курсора в тексте ещё не было).
    pub cursor_pointer: Option<String>,
    pub convert: ConvertState,
    add: AddItem,
    /// Первый показ вкладки уже открыл сейв из списка.
    auto_opened: bool,
    /// Последний собранный текст с подсветкой: `(отпечаток, строка с ошибкой, задание)`.
    job_cache: Option<(u64, usize, egui::text::LayoutJob)>,
}

impl SavesPage {
    #[must_use]
    pub fn new(game_root: PathBuf) -> Self {
        Self {
            editor: Editor::new(game_root),
            right: RightPane::default(),
            cursor_pointer: None,
            convert: ConvertState::default(),
            add: AddItem::default(),
            auto_opened: false,
            job_cache: None,
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui) {
        // Первый показ: открыть первый сейв списка (только чтение, на диск ничего не пишется).
        if !self.auto_opened {
            self.auto_opened = true;
            if self.editor.selected.is_none() && !self.editor.files.is_empty() {
                self.editor.open(0);
            }
        }
        self.editor
            .poll_catalog(self.editor.section == Section::Items);
        if matches!(self.editor.catalog, CatalogState::Loading(_)) {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(100));
        }
        ui.heading("Сейвы");
        ui.label(
            RichText::new(
                "Сейвы порта (JSON) из каталога saves. .sav оригинала здесь не правятся, их конвертирует блок «Конвертация» ниже. Копия прежнего файла — «имя.bak».",
            )
            .weak()
            .small(),
        );
        self.convert_block(ui);
        self.file_row(ui);
        if self.editor.doc.is_none() {
            self.status_line(ui);
            return;
        }
        ui.add_space(2.0);
        self.section_row(ui);
        self.notes(ui);
        self.save_bar(ui);
        ui.separator();
        let height = ui.available_height().max(240.0);
        let gap = 12.0;
        let left_width = ((ui.available_width() - gap) * JSON_SHARE).max(200.0);
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(left_width, height),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(left_width);
                    self.json_pane(ui, height);
                },
            );
            ui.add_space(gap);
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.right, RightPane::Describe, "Описание");
                    ui.selectable_value(&mut self.right, RightPane::Form, "Форма");
                });
                match self.right {
                    RightPane::Describe => self.describe_pane(ui, height),
                    RightPane::Form => self.form_pane(ui, height),
                }
            });
        });
    }

    /// Перечитать список сейвов оригинала.
    fn refresh_originals(&mut self) {
        let current = self
            .convert
            .selected
            .and_then(|i| self.convert.files.get(i))
            .cloned();
        self.convert.files = convert::list_originals(self.editor.game_root());
        self.convert.selected = current
            .and_then(|path| self.convert.files.iter().position(|p| *p == path))
            .or_else(|| (!self.convert.files.is_empty()).then_some(0));
        self.convert.listed = true;
    }

    /// Забрать итог фоновой конвертации, если он готов.
    fn poll_convert(&mut self, ui: &egui::Ui) {
        let Some(receiver) = &self.convert.running else {
            return;
        };
        match receiver.try_recv() {
            Ok(result) => {
                self.convert.running = None;
                if result.is_ok() {
                    self.editor.refresh_files();
                }
                self.convert.last = Some(result);
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(100));
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.convert.running = None;
                self.convert.last = Some(Err("конвертация оборвалась без ответа".to_owned()));
            }
        }
    }

    /// Блок «Конвертация»: выбрать `.sav`, сконвертировать в `saveN.json`, показать итог и то, что не сконвертировано.
    fn convert_block(&mut self, ui: &mut egui::Ui) {
        if !self.convert.listed {
            self.refresh_originals();
        }
        self.poll_convert(ui);
        egui::CollapsingHeader::new(RichText::new("Конвертация сейва ремастера (.sav) в JSON порта").strong())
            .id_salt("convert_sav")
            .default_open(self.editor.files.is_empty())
            .show(ui, |ui| {
                ui.label(
                    RichText::new(
                        "Берёт .sav оригинала из saves/ и записывает рядом saveN.json, который игра грузит как свой. Если такой JSON уже есть, прежний сохраняется копией «.json.bak».",
                    )
                    .weak()
                    .small(),
                );
                ui.horizontal(|ui| {
                    ui.label(".sav:");
                    let shown = |editor: &Editor, path: &PathBuf| editor.shown(path);
                    let selected_text = self
                        .convert
                        .selected
                        .and_then(|i| self.convert.files.get(i))
                        .map_or_else(|| "— нет .sav —".to_owned(), |p| shown(&self.editor, p));
                    let mut picked = None;
                    egui::ComboBox::from_id_salt("convert_file")
                        .selected_text(selected_text)
                        .width(300.0)
                        .show_ui(ui, |ui| {
                            for (index, path) in self.convert.files.iter().enumerate() {
                                if ui
                                    .selectable_label(
                                        self.convert.selected == Some(index),
                                        shown(&self.editor, path),
                                    )
                                    .clicked()
                                {
                                    picked = Some(index);
                                }
                            }
                        });
                    if picked.is_some() {
                        self.convert.selected = picked;
                    }
                    if ui.button("Обновить").clicked() {
                        self.refresh_originals();
                    }
                });
                let source = self
                    .convert
                    .selected
                    .and_then(|i| self.convert.files.get(i))
                    .cloned();
                if let Some(source) = &source {
                    let target = convert::target_for(source);
                    let overwrite = target.is_file();
                    ui.label(
                        RichText::new(format!(
                            "Будет записан {}{}",
                            self.editor.shown(&target),
                            if overwrite {
                                " (такой файл есть: прежний уйдёт в копию .bak)"
                            } else {
                                ""
                            }
                        ))
                        .small(),
                    );
                } else {
                    ui.label(
                        RichText::new("В saves/ нет сейвов оригинала (*.sav).")
                            .color(theme::WARN)
                            .small(),
                    );
                }
                let busy = self.convert.running.is_some();
                let button = ui.add_enabled(
                    source.is_some() && !busy,
                    egui::Button::new(if busy { "Конвертирую…" } else { "Конвертировать в JSON" }),
                );
                if button.clicked() {
                    if let Some(source) = source {
                        let root = self.editor.game_root().to_path_buf();
                        let (sender, receiver) = std::sync::mpsc::channel();
                        std::thread::spawn(move || {
                            let _ = sender.send(convert::convert(&root, &source));
                        });
                        self.convert.running = Some(receiver);
                        self.convert.last = None;
                    }
                }
                self.convert_result(ui);
            });
    }

    /// Итог последней конвертации: что записано и честный список того, что не сконвертировано.
    fn convert_result(&self, ui: &mut egui::Ui) {
        match &self.convert.last {
            None => {}
            Some(Err(error)) => {
                ui.label(
                    RichText::new(self.editor.clean(&format!("Не получилось: {error}")))
                        .color(Color32::LIGHT_RED)
                        .small(),
                );
            }
            Some(Ok(report)) => {
                ui.label(
                    RichText::new(format!(
                        "Готово: {} -> {} (карта {}, имя слота «{}», сконвертировано кусков: {}).",
                        self.editor.shown(&report.source),
                        self.editor.shown(&report.target),
                        report.level,
                        report.description,
                        report.imported
                    ))
                    .color(Color32::from_rgb(120, 200, 120))
                    .small(),
                );
                if let Some(backup) = &report.backup {
                    ui.label(
                        RichText::new(format!(
                            "Прежний JSON сохранён: {}",
                            self.editor.shown(backup)
                        ))
                        .small(),
                    );
                }
                if !report.skipped.is_empty() || !report.notes.is_empty() {
                    egui::CollapsingHeader::new(
                        RichText::new(format!(
                            "Не сконвертировано кусков: {}; замечаний: {}",
                            report.skipped.len(),
                            report.notes.len()
                        ))
                        .small(),
                    )
                    .id_salt("convert_skipped")
                    .show(ui, |ui| {
                        for (name, reason) in &report.skipped {
                            ui.label(RichText::new(format!("{name}: {reason}")).weak().small());
                        }
                        for note in &report.notes {
                            ui.label(RichText::new(self.editor.clean(note)).weak().small());
                        }
                    });
                }
            }
        }
    }

    fn file_row(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Сейв:");
            let selected_text = self
                .editor
                .selected
                .and_then(|i| self.editor.files.get(i))
                .map_or_else(|| "— выберите —".to_owned(), |path| self.editor.shown(path));
            let mut picked = None;
            egui::ComboBox::from_id_salt("save_file")
                .selected_text(selected_text)
                .width(300.0)
                .show_ui(ui, |ui| {
                    for (index, path) in self.editor.files.iter().enumerate() {
                        if ui
                            .selectable_label(
                                self.editor.selected == Some(index),
                                self.editor.shown(path),
                            )
                            .clicked()
                        {
                            picked = Some(index);
                        }
                    }
                });
            if let Some(index) = picked {
                self.editor.open(index);
            }
            if ui.button("Обновить список").clicked() {
                self.editor.refresh_files();
            }
            if self.editor.files.is_empty() {
                ui.label(
                    RichText::new("В saves/ нет сейвов порта (*.json).")
                        .color(theme::WARN)
                        .small(),
                );
            }
        });
    }

    fn section_row(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            for section in sections::ALL {
                if ui
                    .selectable_label(
                        self.editor.section == section,
                        RichText::new(section.title()).size(theme::SIZE_TAB - 2.0),
                    )
                    .clicked()
                {
                    self.editor.set_section(section);
                }
            }
        });
        ui.label(RichText::new(self.editor.section.summary()).weak().small());
    }

    /// Чего в сейве нет и что порт не сохраняет вовсе — честно, без замалчивания.
    fn notes(&mut self, ui: &mut egui::Ui) {
        for line in self.editor.absent() {
            ui.label(RichText::new(line).color(theme::WARN).small());
        }
        egui::CollapsingHeader::new(
            RichText::new("Что порт в сейве не хранит (так задумано)").small(),
        )
        .id_salt("not_saved")
        .show(ui, |ui| {
            for line in sections::NOT_SAVED {
                ui.label(RichText::new(line).weak().small());
            }
        });
    }

    fn status_line(&self, ui: &mut egui::Ui) {
        if let Some((text, is_error)) = &self.editor.message {
            let color = if *is_error {
                Color32::LIGHT_RED
            } else {
                Color32::from_rgb(120, 200, 120)
            };
            ui.label(RichText::new(self.editor.clean(text)).color(color).small());
        }
    }

    fn save_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            let verdict = self.editor.can_save();
            let button = ui.add_enabled(verdict.is_ok(), egui::Button::new("Записать сейв"));
            if let Err(reason) = &verdict {
                button.on_disabled_hover_text(reason);
            } else if button.clicked() {
                self.editor.save();
            }
            if ui
                .add_enabled(self.editor.dirty(), egui::Button::new("Отменить правки"))
                .clicked()
            {
                self.editor.revert();
            }
            if self.editor.dirty() {
                ui.label(
                    RichText::new("есть несохранённые правки")
                        .color(theme::WARN)
                        .small(),
                );
            }
            match &self.editor.validation {
                Ok(()) => {
                    ui.label(RichText::new("игра прочтёт этот сейв").small().weak());
                }
                Err(error) => {
                    ui.label(
                        RichText::new(self.editor.clean(&format!("игра не прочтёт: {error}")))
                            .color(Color32::LIGHT_RED)
                            .small(),
                    );
                }
            }
        });
        self.status_line(ui);
    }

    // ---- левая половина: текст JSON ----

    fn json_pane(&mut self, ui: &mut egui::Ui, height: f32) {
        ui.label(RichText::new("JSON секции").strong());
        if self.editor.section == Section::Raw {
            self.raw_part_picker(ui);
        }
        let error_line = self.editor.text_error.as_ref().map_or(0, |e| e.line);
        let cache = &mut self.job_cache;
        let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, wrap_width: f32| {
            let text = text.as_str();
            let mut job = highlighted_job(cache, text, error_line);
            job.wrap.max_width = wrap_width;
            ui.fonts_mut(|fonts| fonts.layout_job(job))
        };
        let body_height = (height - 90.0).max(120.0);
        let mut edited = false;
        let mut cursor: Option<usize> = None;
        egui::ScrollArea::vertical()
            .id_salt("json_scroll")
            .max_height(body_height)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let output = egui::TextEdit::multiline(&mut self.editor.text)
                    .code_editor()
                    .desired_width(f32::INFINITY)
                    .desired_rows(12)
                    .layouter(&mut layouter)
                    .show(ui);
                edited = output.response.changed();
                cursor = output
                    .state
                    .cursor
                    .char_range()
                    .map(|range| range.primary.index.0);
            });
        if edited {
            self.editor.text_edited();
        }
        if let Some(index) = cursor {
            let byte = cursor_path::byte_of_char(&self.editor.text, index);
            self.cursor_pointer = cursor_path::pointer_at(&self.editor.text, byte);
        }
        if let Some(TextError { message, .. }) = &self.editor.text_error {
            ui.label(
                RichText::new(self.editor.clean(message))
                    .color(Color32::LIGHT_RED)
                    .small(),
            );
        } else if self.editor.text_dirty {
            ui.label(
                RichText::new("Текст изменён, но не применён к форме.")
                    .color(theme::WARN)
                    .small(),
            );
        }
        ui.horizontal(|ui| {
            let can_apply = self.editor.text_dirty && self.editor.text_error.is_none();
            if ui
                .add_enabled(can_apply, egui::Button::new("Применить JSON"))
                .on_hover_text(
                    "Перенести правки текста в форму и в сейв (запись на диск — отдельной кнопкой)",
                )
                .clicked()
            {
                self.editor.apply_text();
            }
            if ui
                .add_enabled(self.editor.text_dirty, egui::Button::new("Сбросить текст"))
                .clicked()
            {
                self.editor.rebuild();
            }
        });
    }

    fn raw_part_picker(&mut self, ui: &mut egui::Ui) {
        let keys = self
            .editor
            .doc
            .as_ref()
            .map(|doc| sections::top_keys(&doc.root))
            .unwrap_or_default();
        let current = self
            .editor
            .raw_part
            .clone()
            .unwrap_or_else(|| "весь сейв".to_owned());
        let mut picked: Option<Option<String>> = None;
        ui.horizontal(|ui| {
            ui.label("Часть:");
            egui::ComboBox::from_id_salt("raw_part")
                .selected_text(current)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(self.editor.raw_part.is_none(), "весь сейв")
                        .clicked()
                    {
                        picked = Some(None);
                    }
                    for key in &keys {
                        let on = self.editor.raw_part.as_deref() == Some(key.as_str());
                        if ui.selectable_label(on, key).clicked() {
                            picked = Some(Some(key.clone()));
                        }
                    }
                });
            if self.editor.raw_part.is_none()
                && self.editor.text.len() > crate::saves::editor::RAW_WHOLE_LIMIT
            {
                ui.label(
                    RichText::new("сейв большой: окно может тормозить, выберите часть")
                        .color(theme::WARN)
                        .small(),
                );
            }
        });
        if let Some(part) = picked {
            self.editor.set_raw_part(part);
        }
    }

    // ---- правая часть: описание ключа под курсором ----

    fn describe_pane(&mut self, ui: &mut egui::Ui, height: f32) {
        let Some(pointer) = self.cursor_pointer.clone() else {
            ui.label(
                RichText::new("Щёлкните по ключу или значению в JSON слева: здесь появится его описание. Курсор можно двигать стрелками.")
                    .weak(),
            );
            return;
        };
        // Значение берётся из текста, если он разбирается (правки ещё не применены), иначе из окна секции.
        let parsed = serde_json::from_str::<Value>(&self.editor.text).ok();
        let source = parsed.as_ref().unwrap_or(&self.editor.view);
        let value = source.pointer(&pointer);
        let readonly = self.editor.doc.as_ref().is_some_and(|doc| {
            sections::pairs(self.editor.section, &doc.root)
                .iter()
                .any(|pair| pair.mode == Mode::ReadOnly && pair.view == pointer)
        });
        egui::ScrollArea::vertical()
            .id_salt("describe_scroll")
            .max_height((height - 30.0).max(120.0))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let key = key_of(&pointer);
                let title = if pointer.is_empty() {
                    "Вся секция".to_owned()
                } else {
                    element_label(&pointer).unwrap_or_else(|| label_for(&pointer, key))
                };
                ui.label(RichText::new(title).strong().size(theme::SIZE_TAB));
                if !pointer.is_empty() {
                    ui.label(
                        RichText::new(pointer.trim_start_matches('/').replace('/', "."))
                            .monospace()
                            .color(KEY_COLOR),
                    );
                }
                ui.add_space(6.0);
                match hints::describe(&pointer) {
                    Some(text) => {
                        ui.add(egui::Label::new(text).wrap());
                    }
                    None => {
                        ui.label(RichText::new("Описания у этого ключа нет.").weak());
                    }
                }
                if readonly {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("Только чтение: правка этого поля в сейв не попадёт.")
                            .color(theme::WARN)
                            .small(),
                    );
                }
                ui.add_space(8.0);
                ui.label(RichText::new("Значение").strong());
                ui.add(egui::Label::new(value_summary(value)).wrap());
            });
    }

    // ---- правая часть: форма ----

    fn form_pane(&mut self, ui: &mut egui::Ui, height: f32) {
        ui.label(RichText::new("Форма").strong());
        let readonly: HashSet<String> = self
            .editor
            .doc
            .as_ref()
            .map(|doc| {
                sections::pairs(self.editor.section, &doc.root)
                    .into_iter()
                    .filter(|pair| pair.mode == Mode::ReadOnly)
                    .map(|pair| pair.view)
                    .collect()
            })
            .unwrap_or_default();
        let section = self.editor.section;
        let body_height = (height - 30.0).max(120.0);
        let mut changed = false;
        let editor = &mut self.editor;
        let add = &mut self.add;
        egui::ScrollArea::vertical()
            .id_salt("form_scroll")
            .max_height(body_height)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                let mut view = std::mem::take(&mut editor.view);
                if section == Section::Items {
                    let catalog = editor.catalog();
                    let failure = match &editor.catalog {
                        CatalogState::Failed(error) => Some(editor.clean(error)),
                        _ => None,
                    };
                    changed = items_form(
                        ui,
                        &mut view,
                        catalog,
                        add,
                        failure.as_deref(),
                        matches!(editor.catalog, CatalogState::Loading(_)),
                    );
                } else {
                    let ctx = FormCtx {
                        readonly: &readonly,
                        order: sections::top_order(section),
                        open_depth: if section == Section::Raw { 1 } else { 3 },
                    };
                    changed = form(ui, &ctx, &mut view, "", "", 0);
                }
                editor.view = view;
            });
        if changed {
            self.editor.form_edited();
        }
    }
}

/// Значение для правой части: коротко, без простыни вложенных полей.
fn value_summary(value: Option<&Value>) -> RichText {
    const LIMIT: usize = 400;
    match value {
        None => RichText::new("— нет в тексте —").weak(),
        Some(Value::Object(map)) => RichText::new(format!("объект, полей: {}", map.len())).weak(),
        Some(Value::Array(list)) => {
            RichText::new(format!("список, элементов: {}", list.len())).weak()
        }
        Some(Value::Null) => RichText::new("пусто (null)").color(WORD_COLOR),
        Some(Value::Bool(on)) => {
            RichText::new(if *on { "да (true)" } else { "нет (false)" }).color(WORD_COLOR)
        }
        Some(Value::Number(number)) => RichText::new(number.to_string())
            .monospace()
            .color(NUMBER_COLOR),
        Some(Value::String(text)) => {
            let short: String = text.chars().take(LIMIT).collect();
            let tail = if text.chars().count() > LIMIT {
                "…"
            } else {
                ""
            };
            RichText::new(format!("«{short}{tail}»")).color(TEXT_COLOR)
        }
    }
}

/// Подпись элемента списка с именованными ячейками (`levelup` — «сила» и т. д.).
fn element_label(pointer: &str) -> Option<String> {
    let (list, last) = pointer.rsplit_once('/')?;
    let index = last.parse::<usize>().ok()?;
    hints::index_label(&hints::normalize(list), index)
}

// ---- подсветка ----

fn fingerprint(text: &str, error_line: usize) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    error_line.hash(&mut hasher);
    hasher.finish()
}

fn highlighted_job(
    cache: &mut Option<(u64, usize, egui::text::LayoutJob)>,
    text: &str,
    error_line: usize,
) -> egui::text::LayoutJob {
    let key = fingerprint(text, error_line);
    if let Some((cached_key, _, job)) = cache {
        if *cached_key == key {
            return job.clone();
        }
    }
    let job = build_job(text, error_line);
    *cache = Some((key, error_line, job.clone()));
    job
}

/// Строка текста с номером `line` (с 1) как диапазон байт.
fn line_range(text: &str, line: usize) -> Option<(usize, usize)> {
    if line == 0 {
        return None;
    }
    let mut start = 0;
    for (number, piece) in text.split_inclusive('\n').enumerate() {
        if number + 1 == line {
            return Some((start, start + piece.len()));
        }
        start += piece.len();
    }
    None
}

fn build_job(text: &str, error_line: usize) -> egui::text::LayoutJob {
    let font = egui::TextStyle::Monospace;
    let font_id = egui::FontId::monospace(theme::SIZE_MONO);
    let _ = font;
    let bad = line_range(text, error_line);
    let mut job = egui::text::LayoutJob::default();
    for (from, to, kind) in highlight::tokens(text) {
        let color = match kind {
            Kind::Key => KEY_COLOR,
            Kind::Text => TEXT_COLOR,
            Kind::Number => NUMBER_COLOR,
            Kind::Word => WORD_COLOR,
            Kind::Punct => theme::HINT,
            Kind::Other if text[from..to].trim().is_empty() => theme::TEXT,
            Kind::Other => Color32::LIGHT_RED,
        };
        // Кусок режется по границам строки с ошибкой, чтобы подкрасить фон только ей.
        let mut cuts = vec![from];
        if let Some((a, b)) = bad {
            for edge in [a, b] {
                if edge > from && edge < to {
                    cuts.push(edge);
                }
            }
        }
        cuts.push(to);
        cuts.sort_unstable();
        for pair in cuts.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if a == b {
                continue;
            }
            let background = if bad.is_some_and(|(s, e)| a >= s && b <= e) {
                ERROR_BACK
            } else {
                Color32::TRANSPARENT
            };
            job.append(
                &text[a..b],
                0.0,
                egui::TextFormat {
                    font_id: font_id.clone(),
                    color,
                    background,
                    ..Default::default()
                },
            );
        }
    }
    job
}

// ---- общая форма ----

struct FormCtx<'a> {
    readonly: &'a HashSet<String>,
    /// Порядок верхних ключей окна секции.
    order: &'a [&'a str],
    /// До какой глубины заголовки открыты сразу (у «сырого JSON» мельче, чем у форм секций).
    open_depth: usize,
}

/// Путь ведёт внутрь не первого элемента списка: такие заголовки закрыты, иначе форма из
/// двадцати героев — одна бесконечная простыня.
fn inside_later_element(pointer: &str) -> bool {
    pointer
        .split('/')
        .any(|token| token.parse::<usize>().is_ok_and(|index| index > 0))
}

/// Пути, где «пусто» — законное значение, и его можно вернуть кнопкой.
const NULLABLE: [&str; 5] = ["pending_entry", "ammo", "rounds", "charge", "difficulty"];

fn key_of(pointer: &str) -> &str {
    pointer.rsplit('/').next().unwrap_or(pointer)
}

fn is_nullable(pointer: &str) -> bool {
    NULLABLE.contains(&key_of(pointer))
}

fn label_for(pointer: &str, fallback: &str) -> String {
    hints::title(pointer).map_or_else(|| fallback.to_owned(), str::to_owned)
}

fn hint_lines(ui: &mut egui::Ui, pointer: &str) {
    if let Some(text) = hints::describe(pointer) {
        ui.label(RichText::new(text).weak().small());
    }
    if !pointer.is_empty() {
        ui.label(
            RichText::new(pointer.trim_start_matches('/').replace('/', "."))
                .monospace()
                .weak()
                .small(),
        );
    }
}

fn label_cell(ui: &mut egui::Ui, text: &str) {
    ui.allocate_ui_with_layout(
        egui::vec2(theme::LABEL_WIDTH * 0.6, theme::ROW_HEIGHT),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.add(egui::Label::new(text).truncate());
        },
    );
}

fn is_container(value: &Value) -> bool {
    value.is_object() || value.is_array()
}

/// Заголовок элемента списка объектов: «Боец 1: Хакер».
fn element_title(pointer: &str, index: usize, value: &Value) -> String {
    let name = value
        .pointer("/placement/display_name")
        .or_else(|| value.get("display_name"))
        .or_else(|| value.get("name"))
        .or_else(|| value.get("person"))
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty());
    let kind = match hints::normalize(pointer).as_str() {
        "squad" => "Персонаж",
        "hero_records" => "Герой",
        _ => "Элемент",
    };
    match name {
        Some(name) => format!("{kind} {}: {name}", index + 1),
        None => format!("{kind} {}", index + 1),
    }
}

/// Рисует значение и возвращает, изменилось ли оно.
fn form(
    ui: &mut egui::Ui,
    ctx: &FormCtx<'_>,
    value: &mut Value,
    pointer: &str,
    label: &str,
    depth: usize,
) -> bool {
    match value {
        Value::Object(_) => object_form(ui, ctx, value, pointer, label, depth),
        Value::Array(_) => array_form(ui, ctx, value, pointer, label, depth),
        _ => leaf_form(ui, ctx, value, pointer, label),
    }
}

fn object_form(
    ui: &mut egui::Ui,
    ctx: &FormCtx<'_>,
    value: &mut Value,
    pointer: &str,
    label: &str,
    depth: usize,
) -> bool {
    let mut changed = false;
    let mut body = |ui: &mut egui::Ui| {
        if !pointer.is_empty() {
            hint_lines(ui, pointer);
        }
        if let Value::Object(map) = value {
            let order = if depth == 0 { ctx.order } else { &[] };
            let keys: Vec<String> = sections::ordered_keys(map, order)
                .into_iter()
                .cloned()
                .collect();
            for key in keys {
                let child = format!("{pointer}/{key}");
                let title = label_for(&child, &key);
                if let Some(inner) = map.get_mut(&key) {
                    changed |= form(ui, ctx, inner, &child, &title, depth + 1);
                }
            }
            if map.is_empty() {
                ui.label(RichText::new("пусто").weak().small());
            }
        }
    };
    if depth == 0 {
        body(ui);
    } else {
        egui::CollapsingHeader::new(RichText::new(label).strong())
            .id_salt(pointer)
            .default_open(depth <= ctx.open_depth && !inside_later_element(pointer))
            .show(ui, |ui| body(ui));
    }
    changed
}

fn array_form(
    ui: &mut egui::Ui,
    ctx: &FormCtx<'_>,
    value: &mut Value,
    pointer: &str,
    label: &str,
    depth: usize,
) -> bool {
    let Value::Array(list) = value else {
        return false;
    };
    let mut changed = false;
    let named_cells = hints::index_label(&hints::normalize(pointer), 0).is_some();
    let all_scalars = list.iter().all(|inner| !is_container(inner));
    egui::CollapsingHeader::new(RichText::new(label).strong())
        .id_salt(pointer)
        .default_open(
            (depth <= ctx.open_depth || (all_scalars && list.len() <= 10))
                && !inside_later_element(pointer),
        )
        .show(ui, |ui| {
            hint_lines(ui, pointer);
            if list.len() > LIST_LIMIT {
                ui.label(
                    RichText::new(format!(
                        "Показаны первые {LIST_LIMIT} из {}: остальное правьте в JSON слева.",
                        list.len()
                    ))
                    .color(theme::WARN)
                    .small(),
                );
            }
            let mut remove: Option<usize> = None;
            let total = list.len();
            for (index, inner) in list.iter_mut().enumerate().take(LIST_LIMIT) {
                let child = format!("{pointer}/{index}");
                if is_container(inner) {
                    let title = element_title(pointer, index, inner);
                    changed |= form(ui, ctx, inner, &child, &title, depth + 1);
                } else {
                    let cell_label = hints::index_label(&hints::normalize(pointer), index)
                        .unwrap_or_else(|| format!("№ {}", index + 1));
                    ui.horizontal(|ui| {
                        changed |= scalar_widget(ui, ctx, inner, &child, &cell_label);
                        if !named_cells
                            && !ctx.readonly.contains(&child)
                            && ui
                                .small_button("−")
                                .on_hover_text("Убрать из списка")
                                .clicked()
                        {
                            remove = Some(index);
                        }
                    });
                }
            }
            if let Some(index) = remove {
                list.remove(index);
                changed = true;
            }
            let plain_strings = !named_cells
                && total <= LIST_LIMIT
                && list.iter().all(Value::is_string)
                && !ctx.readonly.contains(pointer);
            if plain_strings && ui.small_button("+ добавить").clicked() {
                list.push(Value::String(String::new()));
                changed = true;
            }
        });
    changed
}

fn leaf_form(
    ui: &mut egui::Ui,
    ctx: &FormCtx<'_>,
    value: &mut Value,
    pointer: &str,
    label: &str,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        changed = scalar_widget(ui, ctx, value, pointer, label);
    });
    hint_lines(ui, pointer);
    ui.add_space(4.0);
    changed
}

/// Поле одного значения (число, текст, флаг, «пусто»). Возвращает, изменилось ли оно.
fn scalar_widget(
    ui: &mut egui::Ui,
    ctx: &FormCtx<'_>,
    value: &mut Value,
    pointer: &str,
    label: &str,
) -> bool {
    let locked = ctx.readonly.contains(pointer);
    let nullable = is_nullable(pointer);
    let mut changed = false;
    ui.add_enabled_ui(!locked, |ui| match value {
        Value::Bool(flag) => {
            let mut on = *flag;
            if ui.checkbox(&mut on, label).changed() {
                *value = Value::Bool(on);
                changed = true;
            }
        }
        Value::Number(number) => {
            label_cell(ui, label);
            if let Some(mut int) = number.as_i64() {
                if ui.add(egui::DragValue::new(&mut int).speed(1.0)).changed() {
                    *value = Value::from(int);
                    changed = true;
                }
            } else if let Some(mut float) = number.as_f64() {
                if ui
                    .add(egui::DragValue::new(&mut float).speed(0.1).max_decimals(4))
                    .changed()
                {
                    if let Some(new) = serde_json::Number::from_f64(float) {
                        *value = Value::Number(new);
                        changed = true;
                    }
                }
            } else {
                ui.label(RichText::new(number.to_string()).monospace());
            }
            if nullable
                && ui
                    .small_button("∅")
                    .on_hover_text("Сделать пустым (null)")
                    .clicked()
            {
                *value = Value::Null;
                changed = true;
            }
        }
        Value::String(text) => {
            label_cell(ui, label);
            let mut edited = text.clone();
            if ui
                .add(egui::TextEdit::singleline(&mut edited).desired_width(220.0))
                .changed()
            {
                *value = Value::String(edited);
                changed = true;
            }
            if nullable
                && ui
                    .small_button("∅")
                    .on_hover_text("Сделать пустым (null)")
                    .clicked()
            {
                *value = Value::Null;
                changed = true;
            }
        }
        Value::Null => {
            label_cell(ui, label);
            ui.label(RichText::new("пусто").weak());
            if ui.small_button("задать число").clicked() {
                *value = Value::from(0);
                changed = true;
            }
            if ui.small_button("задать текст").clicked() {
                *value = Value::String(String::new());
                changed = true;
            }
        }
        _ => {}
    });
    changed
}

// ---- форма предметов ----

fn items_form(
    ui: &mut egui::Ui,
    view: &mut Value,
    catalog: Option<&Catalog>,
    add: &mut AddItem,
    failure: Option<&str>,
    loading: bool,
) -> bool {
    let mut changed = false;
    if loading {
        ui.label(
            RichText::new("Названия предметов читаются из данных игры…")
                .weak()
                .small(),
        );
    }
    if let Some(error) = failure {
        ui.label(
            RichText::new(format!(
                "Названия из данных игры недоступны ({error}): вводите вручную."
            ))
            .color(theme::WARN)
            .small(),
        );
    }
    let readonly = HashSet::new();
    let ctx = FormCtx {
        readonly: &readonly,
        order: &[],
        open_depth: 3,
    };
    if let Some(squad) = view.get_mut("squad").and_then(Value::as_array_mut) {
        ui.label(RichText::new("Отряд").strong());
        for (index, member) in squad.iter_mut().enumerate() {
            let title = element_title("/squad", index, member);
            egui::CollapsingHeader::new(RichText::new(title).strong())
                .id_salt(format!("items_squad_{index}"))
                .default_open(index == 0)
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(hints::describe("/squad/0/slots").unwrap_or_default())
                            .weak()
                            .small(),
                    );
                    if let Some(slots) = member.get_mut("slots").and_then(Value::as_array_mut) {
                        changed |= slots_editor(ui, &ctx, slots, catalog, add, index);
                    }
                });
        }
    }
    if let Some(records) = view.get_mut("hero_records").and_then(Value::as_array_mut) {
        ui.add_space(6.0);
        ui.label(RichText::new("Записи ушедших героев").strong());
        for (index, record) in records.iter_mut().enumerate() {
            let title = element_title("/hero_records", index, record);
            egui::CollapsingHeader::new(RichText::new(title).strong())
                .id_salt(format!("items_record_{index}"))
                .default_open(false)
                .show(ui, |ui| {
                    changed |= record_editor(ui, &ctx, record, catalog, add, index);
                });
        }
    }
    if view.get("squad").is_none() && view.get("hero_records").is_none() {
        ui.label(RichText::new("В этом сейве нет ни отряда, ни записей героев.").weak());
    }
    changed
}

/// Строка предмета: заголовок раскрывается в подробности, справа кнопка «убрать».
fn removable_row(
    ui: &mut egui::Ui,
    id_salt: String,
    title: &str,
    remove: &mut bool,
    body: impl FnOnce(&mut egui::Ui),
) {
    let id = ui.make_persistent_id(id_salt);
    egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false)
        .show_header(ui, |ui| {
            ui.label(title);
            if ui.small_button("убрать").clicked() {
                *remove = true;
            }
        })
        .body(body);
}

fn slots_editor(
    ui: &mut egui::Ui,
    ctx: &FormCtx<'_>,
    slots: &mut Vec<Value>,
    catalog: Option<&Catalog>,
    add: &mut AddItem,
    owner: usize,
) -> bool {
    let mut changed = false;
    let mut clear: Option<usize> = None;
    let mut occupied = 0;
    for (cell, item) in slots.iter_mut().enumerate() {
        if item.is_null() {
            continue;
        }
        occupied += 1;
        let group = Group::of_cell(cell).map_or("служебная", Group::title);
        let title = format!("[{cell}] {group}: {}", items::describe_item(item));
        let mut remove = false;
        removable_row(
            ui,
            format!("slot_{owner}_{cell}"),
            &title,
            &mut remove,
            |ui| {
                changed |= form(
                    ui,
                    ctx,
                    item,
                    &format!("/squad/{owner}/slots/{cell}"),
                    "",
                    1,
                );
            },
        );
        if remove {
            clear = Some(cell);
        }
    }
    if occupied == 0 {
        ui.label(RichText::new("предметов нет").weak().small());
    }
    if let Some(cell) = clear {
        let _ = items::clear_slot(slots, cell);
        changed = true;
    }
    ui.add_space(4.0);
    if let Some(item) = add_widget(ui, catalog, add, owner, true) {
        let group = add.group;
        match items::add_to_slots(slots, group, item) {
            Ok(_) => changed = true,
            Err(error) => {
                ui.label(RichText::new(error).color(Color32::LIGHT_RED).small());
            }
        }
    }
    changed
}

fn record_editor(
    ui: &mut egui::Ui,
    ctx: &FormCtx<'_>,
    record: &mut Value,
    catalog: Option<&Catalog>,
    add: &mut AddItem,
    owner: usize,
) -> bool {
    let mut changed = false;
    for (key, implants) in [("implants", true), ("items", false)] {
        let pointer = format!("/hero_records/{owner}/{key}");
        ui.label(RichText::new(hints::title(&pointer).unwrap_or(key)).strong());
        if let Some(text) = hints::describe(&pointer) {
            ui.label(RichText::new(text).weak().small());
        }
        let Some(list) = record.get_mut(key).and_then(Value::as_array_mut) else {
            continue;
        };
        let mut remove: Option<usize> = None;
        for (index, entry) in list.iter_mut().enumerate() {
            let text = if implants {
                items::describe_item(entry)
            } else {
                let group = entry.get(0).and_then(Value::as_str).unwrap_or("?");
                let item = entry.get(1).cloned().unwrap_or(Value::Null);
                format!("{group}: {}", items::describe_item(&item))
            };
            let mut gone = false;
            removable_row(
                ui,
                format!("rec_{owner}_{key}_{index}"),
                &text,
                &mut gone,
                |ui| {
                    let target = if implants {
                        Some(&mut *entry)
                    } else {
                        entry.get_mut(1)
                    };
                    if let Some(item) = target {
                        changed |= form(ui, ctx, item, &format!("{pointer}/{index}"), "", 1);
                    }
                },
            );
            if gone {
                remove = Some(index);
            }
        }
        if list.is_empty() {
            ui.label(RichText::new("пусто").weak().small());
        }
        if let Some(index) = remove {
            let _ = items::remove_from_record(list, index);
            changed = true;
        }
        if !implants || key == "implants" {
            let id = owner * 2 + usize::from(implants);
            if let Some(item) = add_widget(ui, catalog, add, id + 10_000, !implants) {
                let group = if implants { Group::Implants } else { add.group };
                match items::add_to_record(list, group, item, implants) {
                    Ok(()) => changed = true,
                    Err(error) => {
                        ui.label(RichText::new(error).color(Color32::LIGHT_RED).small());
                    }
                }
            }
        }
        ui.add_space(6.0);
    }
    changed
}

/// Блок «добавить предмет»: таблица, название (список из данных игры или ввод руками), группа,
/// количество. Возвращает готовый предмет, когда нажата «Добавить».
fn add_widget(
    ui: &mut egui::Ui,
    catalog: Option<&Catalog>,
    add: &mut AddItem,
    id: usize,
    with_group: bool,
) -> Option<Value> {
    let mut result = None;
    egui::CollapsingHeader::new("Добавить предмет")
        .id_salt(format!("add_{id}"))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label("Таблица:");
                egui::ComboBox::from_id_salt(format!("add_table_{id}"))
                    .selected_text(add.table.title())
                    .show_ui(ui, |ui| {
                        for table in Table::ALL {
                            ui.selectable_value(&mut add.table, table, table.title());
                        }
                    });
                if with_group {
                    ui.label("Куда:");
                    egui::ComboBox::from_id_salt(format!("add_group_{id}"))
                        .selected_text(add.group.title())
                        .show_ui(ui, |ui| {
                            for group in Group::ALL {
                                ui.selectable_value(&mut add.group, group, group.title());
                            }
                        });
                }
            });
            let entries: &[Entry] = catalog.map_or(&[], |c| c.entries(add.table));
            ui.horizontal(|ui| {
                ui.label("Название:");
                ui.add(
                    egui::TextEdit::singleline(&mut add.name)
                        .desired_width(200.0)
                        .hint_text("sys_name"),
                );
                if !entries.is_empty() {
                    ui.label("поиск:");
                    ui.add(egui::TextEdit::singleline(&mut add.filter).desired_width(100.0));
                }
            });
            if !entries.is_empty() {
                let needle = add.filter.to_lowercase();
                egui::ScrollArea::vertical()
                    .id_salt(format!("add_list_{id}"))
                    .max_height(120.0)
                    .show(ui, |ui| {
                        for entry in entries.iter().filter(|e| {
                            needle.is_empty()
                                || e.name.to_lowercase().contains(&needle)
                                || e.title.to_lowercase().contains(&needle)
                        }) {
                            let text = if entry.title.is_empty() {
                                entry.name.clone()
                            } else {
                                format!("{} — {}", entry.title, entry.name)
                            };
                            if ui.selectable_label(add.name == entry.name, text).clicked() {
                                add.name.clone_from(&entry.name);
                            }
                        }
                    });
            } else {
                ui.label(
                    RichText::new(
                        "Данных игры для списка нет: название вводится вручную (как в таблице).",
                    )
                    .weak()
                    .small(),
                );
            }
            let known = entries.iter().find(|e| e.name == add.name);
            if add.table == Table::Equipment && known.is_none() {
                ui.horizontal(|ui| {
                    ui.label("Вид предмета:");
                    egui::ComboBox::from_id_salt(format!("add_variant_{id}"))
                        .selected_text(add.variant)
                        .show_ui(ui, |ui| {
                            for variant in
                                ["Implant", "Medikit", "Scanner", "Camera", "Shield", "Key"]
                            {
                                ui.selectable_value(&mut add.variant, variant, variant);
                            }
                        });
                });
            }
            if add.table == Table::Ammunition {
                ui.horizontal(|ui| {
                    ui.label("Патронов:");
                    ui.add(egui::DragValue::new(&mut add.count).range(0..=100_000));
                });
            }
            ui.horizontal(|ui| {
                let ready = !add.name.trim().is_empty();
                if ui
                    .add_enabled(ready, egui::Button::new("Добавить"))
                    .clicked()
                {
                    let entry = known.cloned().unwrap_or_else(|| Entry {
                        name: add.name.trim().to_owned(),
                        title: String::new(),
                        kind: String::new(),
                        status: String::new(),
                        charge: None,
                    });
                    result = Some(if add.table == Table::Equipment && known.is_none() {
                        manual_equipment(add.variant, &entry.name)
                    } else {
                        items::make_item(add.table, &entry, add.count)
                    });
                }
                ui.separator();
                ui.label("Деньги:");
                ui.add(egui::DragValue::new(&mut add.money).range(0..=1_000_000_000));
                if ui.button("Добавить деньги").clicked() {
                    result = Some(items::money_item(add.money));
                }
            });
            ui.horizontal(|ui| {
                ui.label("Ключ или пропуск (название):");
                ui.add(egui::TextEdit::singleline(&mut add.key).desired_width(160.0));
                if ui
                    .add_enabled(
                        !add.key.trim().is_empty(),
                        egui::Button::new("Добавить ключ"),
                    )
                    .clicked()
                {
                    result = Some(items::key_item(add.key.trim()));
                }
            });
        });
    result
}

/// Снаряжение, которого нет в каталоге: вид выбран руками.
fn manual_equipment(variant: &str, name: &str) -> Value {
    if variant == "Medikit" {
        serde_json::json!({"Medikit": {"equipment": name, "charge": null}})
    } else {
        serde_json::json!({ variant: name })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = include_str!("../../tests/fixtures/save_small.json");

    fn page(tag: &str) -> (SavesPage, PathBuf) {
        let dir = std::env::temp_dir().join(format!("kdr-saves-page-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("saves")).unwrap();
        std::fs::write(dir.join("saves/save0.json"), FIXTURE).unwrap();
        let mut page = SavesPage::new(dir.clone());
        page.editor.open(0);
        (page, dir)
    }

    fn frame(page: &mut SavesPage) {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| page.show(ui));
        output.textures_delta.clear();
    }

    /// Каждая секция рисуется без паники — и с сейвом, и без него.
    #[test]
    fn every_section_renders() {
        let (mut page, dir) = page("render");
        for section in sections::ALL {
            page.editor.set_section(section);
            frame(&mut page);
        }
        let mut empty = SavesPage::new(dir.join("nothing"));
        frame(&mut empty);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn items_render_with_a_catalog_and_after_a_failed_load() {
        let (mut page, dir) = page("items");
        page.editor.set_section(Section::Items);
        let entry = |name: &str| Entry {
            name: name.into(),
            title: format!("Название {name}"),
            kind: String::new(),
            status: String::new(),
            charge: None,
        };
        page.editor.catalog = CatalogState::Ready(Catalog {
            weapons: vec![entry("penta6")],
            ..Catalog::default()
        });
        assert!(page.editor.catalog().is_some());
        frame(&mut page);
        page.editor.catalog = CatalogState::Failed("нет данных".to_owned());
        assert!(page.editor.catalog().is_none());
        frame(&mut page);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn broken_text_renders_with_the_error_line_marked() {
        let (mut page, dir) = page("broken");
        page.editor.set_section(Section::Money);
        page.editor.text = "{\n  \"purse\": {\n    \"amount\": ,\n  }\n}".to_owned();
        page.editor.text_edited();
        frame(&mut page);
        let error = page.editor.text_error.clone().unwrap();
        let job = build_job(&page.editor.text, error.line);
        let marked: String = job
            .sections
            .iter()
            .filter(|s| s.format.background == ERROR_BACK)
            .map(|s| &job.text[s.byte_range.start.0..s.byte_range.end.0])
            .collect();
        assert!(marked.contains("amount"), "{marked:?}");
        assert!(!marked.contains("purse"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn line_ranges_cover_exactly_one_line() {
        let text = "ab\ncd\nef";
        assert_eq!(line_range(text, 2), Some((3, 6)));
        assert_eq!(line_range(text, 3), Some((6, 8)));
        assert_eq!(line_range(text, 4), None);
        assert_eq!(line_range(text, 0), None);
    }

    #[test]
    fn manual_equipment_takes_the_chosen_variant() {
        assert_eq!(
            manual_equipment("Implant", "x"),
            serde_json::json!({"Implant": "x"})
        );
        assert_eq!(
            manual_equipment("Medikit", "m"),
            serde_json::json!({"Medikit": {"equipment": "m", "charge": null}})
        );
    }
}
