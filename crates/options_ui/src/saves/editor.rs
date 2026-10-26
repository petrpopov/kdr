//! Состояние редактора сейвов без egui: открытый сейв, секция, окно секции (`view`), текст JSON
//! рядом с формой, проверки и запись. Окно рисует только то, что здесь лежит, и сообщает о правках
//! методами [`Editor::form_edited`], [`Editor::text_edited`], [`Editor::apply_text`].
use super::items::Catalog;
use super::sections::{self, Section};
use super::{list_saves, SaveDoc};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};

/// Ошибка разбора текста JSON: что и где.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextError {
    pub message: String,
    /// Строка с 1; 0 — место неизвестно.
    pub line: usize,
    pub column: usize,
}

impl TextError {
    #[must_use]
    pub fn from_json(error: &serde_json::Error) -> Self {
        use serde_json::error::Category;
        let what = match error.classify() {
            Category::Syntax => "в записи JSON ошибка",
            Category::Eof => "текст оборван: не хватает продолжения",
            Category::Data => "значение не того вида",
            Category::Io => "текст не читается",
        };
        Self {
            message: format!(
                "Ошибка разбора: {what} (строка {}, столбец {}): {error}",
                error.line(),
                error.column()
            ),
            line: error.line(),
            column: error.column(),
        }
    }
}

/// Каталог названий предметов: читается в фоне, окно не ждёт.
pub enum CatalogState {
    NotRequested,
    Loading(Receiver<Result<Catalog, String>>),
    Ready(Catalog),
    Failed(String),
}

pub struct Editor {
    game_root: PathBuf,
    pub files: Vec<PathBuf>,
    pub selected: Option<usize>,
    pub doc: Option<SaveDoc>,
    pub section: Section,
    /// Кусок «сырого JSON»: `None` — весь сейв.
    pub raw_part: Option<String>,
    /// Окно секции, как оно сейчас в форме.
    pub view: Value,
    /// Текст JSON рядом с формой.
    pub text: String,
    pub text_error: Option<TextError>,
    /// В тексте есть правки, которые ещё не применены к форме.
    pub text_dirty: bool,
    /// Годится ли сейв целиком для игры (загрузчик игры).
    pub validation: Result<(), String>,
    /// Последнее сообщение: `(текст, это ошибка)`.
    pub message: Option<(String, bool)>,
    pub catalog: CatalogState,
}

/// Сейв больше этого (в байтах текста) в «сыром JSON» целиком не открывается сам: окно тормозит.
pub const RAW_WHOLE_LIMIT: usize = 150_000;

impl Editor {
    #[must_use]
    pub fn new(game_root: PathBuf) -> Self {
        let mut editor = Self {
            files: Vec::new(),
            selected: None,
            doc: None,
            section: Section::Characters,
            raw_part: None,
            view: Value::Null,
            text: String::new(),
            text_error: None,
            text_dirty: false,
            validation: Ok(()),
            message: None,
            catalog: CatalogState::NotRequested,
            game_root,
        };
        editor.refresh_files();
        editor
    }

    /// Корень установки игры.
    #[must_use]
    pub fn game_root(&self) -> &Path {
        &self.game_root
    }

    /// Путь для показа: относительно каталога игры, без абсолютных путей машины.
    #[must_use]
    pub fn shown(&self, path: &Path) -> String {
        path.strip_prefix(&self.game_root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/")
    }

    /// Текст для показа: путь каталога игры в нём (если системная ошибка его назвала) заменён
    /// словами, абсолютных путей машины в окне нет.
    #[must_use]
    pub fn clean(&self, text: &str) -> String {
        let root = self.game_root.to_string_lossy();
        if root.is_empty() {
            return text.to_owned();
        }
        text.replace(&*root, "<каталог игры>")
            .replace(&root.replace('\\', "/"), "<каталог игры>")
    }

    /// Перечитать список сейвов каталога `saves`.
    pub fn refresh_files(&mut self) {
        let current = self.selected.and_then(|i| self.files.get(i)).cloned();
        self.files = list_saves(&self.game_root);
        self.selected = current.and_then(|path| self.files.iter().position(|p| *p == path));
    }

    /// Открыть сейв из списка. Несохранённые правки прежнего сейва пропадают.
    pub fn open(&mut self, index: usize) {
        let Some(path) = self.files.get(index).cloned() else {
            return;
        };
        match SaveDoc::open(&path) {
            Ok(doc) => {
                self.selected = Some(index);
                self.doc = Some(doc);
                self.raw_part = None;
                self.rebuild();
                self.message = Some((format!("Открыт {}", self.shown(&path)), false));
            }
            Err(error) => {
                self.message = Some((format!("{}: {error}", self.shown(&path)), true));
            }
        }
    }

    pub fn set_section(&mut self, section: Section) {
        if self.section == section {
            return;
        }
        self.section = section;
        self.raw_part = None;
        self.rebuild();
        if section == Section::Raw && self.text.len() > RAW_WHOLE_LIMIT {
            let first = self
                .doc
                .as_ref()
                .and_then(|doc| sections::top_keys(&doc.root).first().cloned());
            if first.is_some() {
                self.raw_part = first;
                self.rebuild();
            }
        }
    }

    /// Выбрать кусок «сырого JSON» (`None` — весь сейв).
    pub fn set_raw_part(&mut self, part: Option<String>) {
        self.raw_part = part;
        self.rebuild();
    }

    /// Заново собрать окно секции, текст и проверку из дерева сейва.
    pub fn rebuild(&mut self) {
        let Some(doc) = &self.doc else {
            self.view = Value::Null;
            self.text.clear();
            return;
        };
        self.view = match (self.section, &self.raw_part) {
            (Section::Raw, Some(part)) => sections::extract_part(&doc.root, part),
            (section, _) => sections::extract(section, &doc.root),
        };
        self.text = sections::pretty(&self.view, self.section);
        self.text_error = None;
        self.text_dirty = false;
        self.validation = super::check(&doc.root, &self.game_root).map(|_| ());
    }

    /// Принять окно секции в дерево сейва.
    fn commit_view(&mut self) -> Result<usize, String> {
        let Some(doc) = &mut self.doc else {
            return Err("сейв не открыт".to_owned());
        };
        match (self.section, &self.raw_part) {
            (Section::Raw, Some(part)) => sections::apply_part(&mut doc.root, &self.view, part),
            (section, _) => sections::apply(section, &mut doc.root, &self.view),
        }
    }

    /// Форма изменила `self.view`: принять в сейв и обновить текст.
    pub fn form_edited(&mut self) {
        if let Err(error) = self.commit_view() {
            self.message = Some((error, true));
        }
        self.rebuild();
    }

    /// Пользователь правит текст: проверить разбор (применяется отдельной кнопкой).
    pub fn text_edited(&mut self) {
        self.text_dirty = true;
        self.text_error = serde_json::from_str::<Value>(&self.text)
            .err()
            .map(|error| TextError::from_json(&error));
    }

    /// Применить текст к форме и сейву.
    pub fn apply_text(&mut self) {
        let parsed = match serde_json::from_str::<Value>(&self.text) {
            Ok(value) => value,
            Err(error) => {
                self.text_error = Some(TextError::from_json(&error));
                return;
            }
        };
        let before = std::mem::replace(&mut self.view, parsed);
        match self.commit_view() {
            Ok(0) => self.message = Some(("В тексте нет изменений".to_owned(), false)),
            Ok(count) => self.message = Some((format!("Применено изменений: {count}"), false)),
            Err(error) => {
                self.view = before;
                self.message = Some((error, true));
            }
        }
        self.rebuild();
    }

    /// Можно ли записать сейв сейчас; иначе — почему нет.
    ///
    /// # Errors
    /// Причина по-русски.
    pub fn can_save(&self) -> Result<(), String> {
        let Some(doc) = &self.doc else {
            return Err("сейв не открыт".to_owned());
        };
        if let Some(error) = &self.text_error {
            return Err(format!("в тексте JSON ошибка: {}", error.message));
        }
        if self.text_dirty {
            return Err("в тексте есть неприменённые правки: нажмите «Применить JSON»".to_owned());
        }
        if let Err(error) = &self.validation {
            return Err(format!("игра не прочтёт такой сейв: {error}"));
        }
        if !doc.dirty() {
            return Err("изменений нет".to_owned());
        }
        Ok(())
    }

    /// Записать сейв (с копией `.bak`).
    pub fn save(&mut self) -> bool {
        if let Err(reason) = self.can_save() {
            self.message = Some((format!("Не записано: {reason}"), true));
            return false;
        }
        let Some(doc) = &mut self.doc else {
            return false;
        };
        match doc.save() {
            Ok(report) => {
                self.message = Some((
                    format!(
                        "Записано: {} (прежний файл — {})",
                        self.shown(&report.path),
                        self.shown(&report.backup)
                    ),
                    false,
                ));
                self.rebuild();
                true
            }
            Err(error) => {
                self.message = Some((format!("Не записано: {error}"), true));
                false
            }
        }
    }

    /// Вернуть сейв к виду на диске.
    pub fn revert(&mut self) {
        if let Some(doc) = &mut self.doc {
            doc.revert();
        }
        self.rebuild();
        self.message = Some(("Правки отменены".to_owned(), false));
    }

    /// Есть ли несохранённые правки (в дереве или в тексте).
    #[must_use]
    pub fn dirty(&self) -> bool {
        self.text_dirty || self.doc.as_ref().is_some_and(SaveDoc::dirty)
    }

    /// Чего секции не хватает в этом сейве.
    #[must_use]
    pub fn absent(&self) -> Vec<String> {
        self.doc
            .as_ref()
            .map(|doc| sections::absent(self.section, &doc.root))
            .unwrap_or_default()
    }

    /// Запросить названия предметов из данных игры (один раз) и забрать готовые.
    pub fn poll_catalog(&mut self, want: bool) {
        match &self.catalog {
            CatalogState::NotRequested if want => {
                let (sender, receiver) = std::sync::mpsc::channel();
                let root = self.game_root.clone();
                std::thread::spawn(move || {
                    let _ = sender.send(Catalog::load(&root));
                });
                self.catalog = CatalogState::Loading(receiver);
            }
            CatalogState::Loading(receiver) => match receiver.try_recv() {
                Ok(Ok(catalog)) => self.catalog = CatalogState::Ready(catalog),
                Ok(Err(error)) => self.catalog = CatalogState::Failed(error),
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.catalog = CatalogState::Failed("чтение данных игры оборвалось".to_owned());
                }
            },
            _ => {}
        }
    }

    /// Готовый каталог названий.
    #[must_use]
    pub fn catalog(&self) -> Option<&Catalog> {
        match &self.catalog {
            CatalogState::Ready(catalog) if !catalog.is_empty() => Some(catalog),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const FIXTURE: &str = include_str!("../../tests/fixtures/save_small.json");

    fn editor(tag: &str) -> (Editor, PathBuf) {
        let dir = std::env::temp_dir().join(format!("kdr-editor-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("saves")).unwrap();
        std::fs::write(dir.join("saves/save0.json"), FIXTURE).unwrap();
        let mut editor = Editor::new(dir.clone());
        editor.open(0);
        (editor, dir)
    }

    #[test]
    fn opening_fills_the_form_and_the_text_with_the_same_content() {
        let (editor, dir) = editor("open");
        assert!(editor.doc.is_some());
        let parsed: Value = serde_json::from_str(&editor.text).unwrap();
        assert_eq!(parsed, editor.view);
        assert!(editor.validation.is_ok());
        assert_eq!(editor.shown(&editor.files[0]), "saves/save0.json");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_form_edit_updates_the_text_and_a_text_edit_updates_the_form() {
        let (mut editor, dir) = editor("sync");
        editor.set_section(Section::Money);
        editor.view["purse"]["amount"] = json!(777);
        editor.form_edited();
        assert!(editor.text.contains("777"));
        assert!(editor.dirty());

        editor.text = editor.text.replace("777", "888");
        editor.text_edited();
        assert!(editor.text_dirty && editor.text_error.is_none());
        assert!(
            editor.can_save().is_err(),
            "пока текст не применён, писать нельзя"
        );
        editor.apply_text();
        assert_eq!(editor.view["purse"]["amount"], 888);
        assert_eq!(editor.doc.as_ref().unwrap().root["purse"]["amount"], 888);
        assert!(editor.can_save().is_ok());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn broken_json_is_reported_with_a_place_and_blocks_saving() {
        let (mut editor, dir) = editor("broken");
        editor.set_section(Section::Money);
        editor.text = "{\n  \"purse\": {\n    \"amount\": 5,\n  }\n}".to_owned();
        editor.text_edited();
        let error = editor.text_error.clone().expect("ошибка разбора");
        assert_eq!(error.line, 4);
        assert!(error.message.contains("строка 4"));
        assert!(editor.can_save().is_err());
        assert!(!editor.save());
        editor.apply_text();
        assert!(editor.text_error.is_some());
        assert!(!editor.doc.as_ref().unwrap().dirty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_text_the_section_cannot_take_is_refused_and_the_form_stays() {
        let (mut editor, dir) = editor("refuse");
        editor.set_section(Section::Money);
        editor.text = r#"{"purse": {"amount": "много", "enabled": true}}"#.to_owned();
        editor.text_edited();
        editor.apply_text();
        assert!(editor.message.as_ref().unwrap().1);
        assert_eq!(
            editor.view["purse"]["amount"],
            editor.doc.as_ref().unwrap().root["purse"]["amount"]
        );
        assert!(!editor.dirty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_tree_the_game_cannot_read_blocks_saving_with_the_reason() {
        let (mut editor, dir) = editor("invalid");
        editor.set_section(Section::Raw);
        editor.set_raw_part(Some("header".to_owned()));
        editor.view["header"]["format_version"] = json!(77);
        editor.form_edited();
        let reason = editor.can_save().unwrap_err();
        assert!(reason.contains("77"), "{reason}");
        assert!(!editor.save());
        editor.revert();
        assert!(editor.validation.is_ok());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn saving_writes_the_file_a_backup_and_reports_relative_paths() {
        let (mut editor, dir) = editor("save");
        editor.set_section(Section::Money);
        editor.view["purse"]["amount"] = json!(12);
        editor.form_edited();
        assert!(editor.save());
        let (text, is_error) = editor.message.clone().unwrap();
        assert!(!is_error);
        assert!(text.contains("saves/save0.json") && text.contains("saves/save0.json.bak"));
        assert!(
            !text.contains(&*dir.to_string_lossy()),
            "в сообщении нет абсолютного пути"
        );
        assert!(dir.join("saves/save0.json.bak").is_file());
        assert!(!editor.dirty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn every_section_builds_a_form_and_text_for_the_fixture() {
        let (mut editor, dir) = editor("sections");
        for section in sections::ALL {
            editor.set_section(section);
            let parsed: Value = serde_json::from_str(&editor.text).unwrap();
            assert_eq!(parsed, editor.view, "{}", section.title());
            assert!(editor.validation.is_ok());
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn shown_text_never_names_the_machine_path() {
        let (editor, dir) = editor("clean");
        let raw = format!("cannot read {}/Scripts/x.txt", dir.display());
        let cleaned = editor.clean(&raw);
        assert_eq!(cleaned, "cannot read <каталог игры>/Scripts/x.txt");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_missing_piece_is_listed_not_hidden() {
        let (mut editor, dir) = editor("absent");
        editor.set_section(Section::Money);
        assert!(editor.absent().is_empty());
        editor.doc.as_mut().unwrap().root["purse"] = Value::Null;
        editor.rebuild();
        assert_eq!(editor.view, json!({}));
        assert!(editor.absent()[0].contains("purse"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
