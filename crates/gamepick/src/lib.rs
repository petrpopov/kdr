//! Окно выбора папки с установленной игрой: одно на `kdrport` и `kdrport-options`.
//!
//! Логика ([`Picker`]: проверка выбранной папки, «Повторить», запоминание) не знает про окно и
//! проверяется тестами; рисует её [`Picker::show`] (egui), а [`run_window`] — отдельное маленькое
//! окно для игры. Окно настроек встраивает тот же [`Picker`] в своё окно.
//!
//! Два вида окна ([`options::game_dir::Lookup`]):
//! * игра не найдена — «Укажите папку с установленной игрой…»;
//! * последняя выбранная установка есть, но папка недоступна (внешний диск не подключён) — «Папка
//!   игры … недоступна» и кнопка «Повторить». Список при этом НЕ меняется: последняя выбранная
//!   меняется только после удачного нового выбора.
//!
//! В обоих видах — сохранённые установки списком ([`options::installs`], то же, что в окне
//! настроек; недоступные серые), «Добавить каталог игры…», «Распаковать игру из установщика…»
//! ([`unpacking`]) и «Выход».
#![forbid(unsafe_code)]

pub mod unpacking;

use options::game_dir::{validate_game_dir, Lookup};
use options::installs::{Install, Installs};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub use eframe::egui;

/// Подсказка под заголовком: какие игры понимает порт и что должно быть в папке.
pub const GAMES_HINT: &str = "Подходит папка одной из игр: «Код Доступа: Рай» (ремастер или 1.8), \
«Власть Закона: Полицейские истории». В ней должна быть папка Data с паками игры \
(или распакованные данные). Программа игры (.exe) не нужна.";

/// Кнопка добавления установки (одна подпись в окне выбора и в окне настроек).
pub const ADD_LABEL: &str = "Добавить каталог игры…";

/// Что нажал пользователь.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Выбрана папка (ответ системного диалога или установка из списка).
    Choose(PathBuf),
    /// «Повторить»: проверить тот же запомненный путь заново.
    Retry,
    /// «Распаковать игру из установщика…»: (файл установщика, каталог распаковки). Распаковку
    /// запускает окно ([`unpacking::UnpackJob`]), по готовности — [`Action::Choose`] каталога.
    Unpack(PathBuf, PathBuf),
    /// «Выход».
    Exit,
}

/// Состояние окна выбора.
#[derive(Debug, Clone)]
pub struct Picker {
    /// Запомненный, но недоступный путь (`None` — просто «укажите папку»).
    pub unavailable: Option<PathBuf>,
    /// Последний отказ или предупреждение, показывается красным под текстом.
    pub message: Option<String>,
    /// Выбранная и проверенная папка игры: окно можно закрывать.
    pub chosen: Option<PathBuf>,
    /// Нажат «Выход».
    pub exit: bool,
    /// Сохранённые установки и доступна ли папка сейчас (проверяется один раз, при открытии окна).
    pub installs: Vec<(Install, bool)>,
}

impl Picker {
    /// Окно по итогу поиска без списка установок. `Found` окно не нужно, но тогда оно сразу «выбрано».
    #[must_use]
    pub fn new(lookup: Lookup) -> Self {
        Self::with_installs(lookup, &Installs::default())
    }

    /// Окно по итогу поиска со списком сохранённых установок.
    #[must_use]
    pub fn with_installs(lookup: Lookup, installs: &Installs) -> Self {
        let mut picker = Self {
            unavailable: None,
            message: None,
            chosen: None,
            exit: false,
            installs: installs
                .items()
                .iter()
                .map(|item| (item.clone(), item.path.is_dir()))
                .collect(),
        };
        match lookup {
            Lookup::Found(path) => picker.chosen = Some(path),
            Lookup::SavedUnavailable(path) => picker.unavailable = Some(path),
            Lookup::NotFound => {}
        }
        picker
    }

    /// Применяет действие. `remember` запоминает удачный выбор (в игре — `options::game_dir::remember`,
    /// в тестах подменяется).
    pub fn apply(
        &mut self,
        action: Action,
        remember: &mut dyn FnMut(&Path) -> std::io::Result<()>,
    ) {
        match action {
            Action::Exit => self.exit = true,
            Action::Unpack(..) => {}
            Action::Choose(path) => match validate_game_dir(&path) {
                Ok(_) => {
                    self.message = remember(&path)
                        .err()
                        .map(|error| format!("Выбор принят, но не сохранён: {error}"));
                    self.unavailable = None;
                    self.chosen = Some(path);
                }
                Err(reason) => {
                    self.message = Some(format!("{} {reason}", path.display()));
                }
            },
            Action::Retry => {
                let Some(path) = self.unavailable.clone() else {
                    return;
                };
                match validate_game_dir(&path) {
                    // Путь тот же и уже записан в файле: перезаписывать нечего.
                    Ok(_) => {
                        self.message = None;
                        self.unavailable = None;
                        self.chosen = Some(path);
                    }
                    Err(reason) => {
                        self.message = Some(format!("Папка игры по-прежнему недоступна. {reason}"));
                    }
                }
            }
        }
    }

    /// Заголовок окна.
    #[must_use]
    pub fn heading(&self) -> String {
        match &self.unavailable {
            Some(path) => format!(
                "Папка игры {} недоступна (диск не подключён?)",
                path.display()
            ),
            None => "Укажите папку с установленной игрой".to_owned(),
        }
    }

    /// Рисует окно и возвращает нажатое действие (системный диалог папки открывается здесь же).
    pub fn show(&mut self, ui: &mut egui::Ui) -> Option<Action> {
        let mut action = None;
        ui.add_space(12.0);
        ui.heading(self.heading());
        ui.add_space(8.0);
        ui.label(GAMES_HINT);
        if let Some(message) = &self.message {
            ui.add_space(8.0);
            ui.colored_label(egui::Color32::from_rgb(220, 80, 80), message);
        }
        if !self.installs.is_empty() {
            ui.add_space(12.0);
            ui.label("Сохранённые установки:");
            for (install, available) in &self.installs {
                let text = if *available {
                    install.label()
                } else {
                    format!("{} (недоступна)", install.label())
                };
                if ui
                    .add_enabled(*available, egui::Button::new(text))
                    .clicked()
                {
                    action = Some(Action::Choose(install.path.clone()));
                }
            }
        }
        ui.add_space(16.0);
        ui.horizontal_wrapped(|ui| {
            if self.unavailable.is_some() && ui.button("Повторить").clicked() {
                action = Some(Action::Retry);
            }
            if ui.button(ADD_LABEL).clicked() {
                if let Some(path) = pick_folder_dialog() {
                    action = Some(Action::Choose(path));
                }
            }
            if ui
                .button(unpacking::UNPACK_LABEL)
                .on_hover_text(unpacking::UNPACK_HINT)
                .clicked()
            {
                if let Some((installer, dest)) = unpacking::pick_installer_and_target() {
                    action = Some(Action::Unpack(installer, dest));
                }
            }
            if ui.button("Выход").clicked() {
                action = Some(Action::Exit);
            }
        });
        action
    }
}

/// Системный диалог выбора папки (кнопка [`ADD_LABEL`]): `None` — отмена.
#[must_use]
pub fn pick_folder_dialog() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Папка с игрой")
        .pick_folder()
}

struct WindowApp {
    picker: Picker,
    result: Arc<Mutex<Option<PathBuf>>>,
    /// Идущая распаковка установщика (пока она идёт, окно показывает только её).
    job: Option<unpacking::UnpackJob>,
}

impl eframe::App for WindowApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let mut action = None;
        if let Some(outcome) = self.job.as_mut().and_then(unpacking::UnpackJob::poll) {
            self.job = None;
            match outcome {
                unpacking::Outcome::Done { dest, .. } => action = Some(Action::Choose(dest)),
                unpacking::Outcome::Failed(reason) => self.picker.message = Some(reason),
            }
        }
        egui::CentralPanel::default().show(ui, |ui| match &self.job {
            Some(job) => {
                ui.add_space(12.0);
                job.show(ui);
            }
            None => action = action.take().or_else(|| self.picker.show(ui)),
        });
        if let Some(Action::Unpack(installer, dest)) = &action {
            self.job = Some(unpacking::UnpackJob::start(
                installer.clone(),
                dest.clone(),
                ctx.clone(),
            ));
        } else if let Some(action) = action {
            self.picker
                .apply(action, &mut |path| options::game_dir::remember(path));
        }
        if self.picker.exit || self.picker.chosen.is_some() {
            if let Ok(mut slot) = self.result.lock() {
                slot.clone_from(&self.picker.chosen);
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

/// Показывает отдельное окно выбора и ждёт его закрытия. `Some(папка)` — выбрана и запомнена,
/// `None` — «Выход» или окно закрыто / не открылось.
#[must_use]
pub fn run_window(lookup: Lookup) -> Option<PathBuf> {
    let result = Arc::new(Mutex::new(None));
    let picker = Picker::with_installs(lookup, &options::game_dir::installs());
    // Под каждую сохранённую установку — строка окна (список длиннее десятка не ждём).
    let rows = picker.installs.len().min(10) as f32;
    let height = 250.0 + if rows > 0.0 { 30.0 + rows * 26.0 } else { 0.0 };
    let app = WindowApp {
        picker,
        result: Arc::clone(&result),
        job: None,
    };
    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("KDRPort")
            .with_inner_size([620.0, height])
            .with_min_inner_size([480.0, 200.0]),
        centered: true,
        ..Default::default()
    };
    let outcome = eframe::run_native("kdrport", native, Box::new(move |_cc| Ok(Box::new(app))));
    if let Err(error) = outcome {
        eprintln!("kdrport: окно выбора папки игры не открылось: {error}");
    }
    result.lock().ok().and_then(|slot| slot.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kdrport-pick-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Распакованный ремастер: игра узнаётся по данным, без исполняемого файла.
    fn make_game(dir: &Path) {
        std::fs::create_dir_all(dir.join("Data")).unwrap();
        std::fs::create_dir_all(dir.join("Maps")).unwrap();
        std::fs::write(dir.join("Maps").join("h_house.mllev"), b"").unwrap();
    }

    #[test]
    fn a_bad_folder_is_refused_with_the_reason_and_nothing_is_saved() {
        let empty = scratch("bad");
        let mut saved = Vec::new();
        let mut picker = Picker::new(Lookup::NotFound);
        picker.apply(Action::Choose(empty.clone()), &mut |p| {
            saved.push(p.to_path_buf());
            Ok(())
        });
        assert!(picker.chosen.is_none());
        assert!(saved.is_empty());
        assert!(picker.message.is_some(), "причина отказа показана");
        // Пустая Data: данные есть, игра не узнана — тоже отказ с причиной.
        std::fs::create_dir_all(empty.join("Data")).unwrap();
        picker.message = None;
        picker.apply(Action::Choose(empty), &mut |_| {
            saved.push(PathBuf::new());
            Ok(())
        });
        assert!(picker.chosen.is_none());
        assert!(saved.is_empty());
        assert!(picker.message.is_some(), "причина отказа показана");
    }

    #[test]
    fn a_good_folder_is_chosen_and_remembered() {
        let game = scratch("good");
        make_game(&game);
        let mut saved = Vec::new();
        let mut picker = Picker::new(Lookup::NotFound);
        picker.apply(Action::Choose(game.clone()), &mut |p| {
            saved.push(p.to_path_buf());
            Ok(())
        });
        assert_eq!(picker.chosen, Some(game.clone()));
        assert_eq!(saved, vec![game]);
        assert!(picker.message.is_none());
    }

    #[test]
    fn a_failed_save_still_accepts_the_choice_with_a_warning() {
        let game = scratch("nosave");
        make_game(&game);
        let mut picker = Picker::new(Lookup::NotFound);
        picker.apply(Action::Choose(game.clone()), &mut |_| {
            Err(std::io::Error::other("диск только для чтения"))
        });
        assert_eq!(picker.chosen, Some(game));
        assert!(
            picker.message.is_some(),
            "предупреждение о несохранённом выборе"
        );
    }

    #[test]
    fn unavailable_saved_path_offers_retry_and_keeps_the_file_untouched() {
        let disk = scratch("disk").join("T7");
        let mut saved = 0;
        let mut picker = Picker::new(Lookup::SavedUnavailable(disk.clone()));
        assert!(picker.heading().contains("недоступна"));
        assert!(picker.heading().contains(&disk.display().to_string()));
        // Диск всё ещё не подключён.
        picker.apply(Action::Retry, &mut |_| {
            saved += 1;
            Ok(())
        });
        assert!(picker.chosen.is_none());
        assert_eq!(picker.unavailable, Some(disk.clone()));
        assert!(picker.message.is_some());
        // Подключили: «Повторить» принимает тот же путь, файл не переписывается.
        make_game(&disk);
        picker.apply(Action::Retry, &mut |_| {
            saved += 1;
            Ok(())
        });
        assert_eq!(picker.chosen, Some(disk));
        assert_eq!(saved, 0, "тот же путь уже записан, переписывать нечего");
    }

    #[test]
    fn exit_and_found_lookup() {
        let mut picker = Picker::new(Lookup::NotFound);
        picker.apply(Action::Exit, &mut |_| Ok(()));
        assert!(picker.exit && picker.chosen.is_none());
        let found = Picker::new(Lookup::Found(PathBuf::from("/g")));
        assert_eq!(found.chosen, Some(PathBuf::from("/g")));
    }

    #[test]
    fn saved_installs_are_listed_with_availability_and_can_be_chosen() {
        let game = scratch("list-game");
        make_game(&game);
        let gone = scratch("list-gone").join("T7");
        let mut list = Installs::default();
        list.add(&game, options::GameKind::KdrRemaster);
        list.select(&gone, options::GameKind::PowerOfLaw);
        let mut picker = Picker::with_installs(Lookup::SavedUnavailable(gone.clone()), &list);
        assert_eq!(picker.installs.len(), 2);
        assert!(picker.installs[0].1, "доступная установка");
        assert!(!picker.installs[1].1, "диск не подключён");
        assert!(picker.installs[0].0.label().starts_with("КДР ремастер — "));
        // Окно с этим списком рисуется.
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let _ = picker.show(ui);
        });
        output.textures_delta.clear();
        // Выбор из списка — тот же путь, что из диалога: проверка и запоминание.
        let mut saved = Vec::new();
        picker.apply(Action::Choose(game.clone()), &mut |p| {
            saved.push(p.to_path_buf());
            Ok(())
        });
        assert_eq!(picker.chosen, Some(game.clone()));
        assert_eq!(saved, vec![game]);
    }
}
