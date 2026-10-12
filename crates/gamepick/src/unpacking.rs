//! «Распаковать игру из установщика…»: выбор файла установщика и папки, распаковка в фоне
//! ([`unpack::unpack`]) с полосой хода и отменой. Общая для окна выбора папки и окна настроек.
//!
//! Куда: выбранная пустая папка — прямо в неё; непустая — в её подпапку с именем установщика
//! ([`unpack_target`]), чтобы не смешать игру с чужими файлами.
use crate::egui;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;

/// Подпись кнопки (одна в окне выбора и в окне настроек).
pub const UNPACK_LABEL: &str = "Распаковать игру из установщика…";

/// Подсказка к кнопке.
pub const UNPACK_HINT: &str = "Для Mac и Linux: достаёт из файла установки игры (setup .exe) \
только данные — паки, видео, звуки. Windows и сам установщик не нужны.";

/// Чем кончилась распаковка.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Готово: каталог игры и строка итога для окна.
    Done { dest: PathBuf, report: String },
    /// Ошибка или отмена: причина для окна.
    Failed(String),
}

/// Системные диалоги: файл установщика, затем папка назначения. `None` — отмена любого.
#[must_use]
pub fn pick_installer_and_target() -> Option<(PathBuf, PathBuf)> {
    let installer = rfd::FileDialog::new()
        .set_title("Файл установщика игры")
        .add_filter("Установщик или архив", &["exe", "EXE", "zip", "ZIP"])
        .add_filter("Все файлы", &["*"])
        .pick_file()?;
    let folder = rfd::FileDialog::new()
        .set_title("Куда распаковать игру")
        .pick_folder()?;
    Some((installer.clone(), unpack_target(&folder, &installer)))
}

/// Каталог распаковки: пустая (или ещё не существующая) папка — она сама; иначе подпапка с
/// именем файла установщика без расширения.
#[must_use]
pub fn unpack_target(folder: &Path, installer: &Path) -> PathBuf {
    let empty = std::fs::read_dir(folder).map_or(true, |mut entries| entries.next().is_none());
    if empty {
        return folder.to_path_buf();
    }
    let stem = installer
        .file_stem()
        .map_or_else(|| "game".into(), |s| s.to_string_lossy().into_owned());
    folder.join(stem)
}

enum Message {
    Progress(unpack::Progress),
    Finished(Outcome),
}

/// Распаковка, идущая в фоновом потоке.
pub struct UnpackJob {
    installer: PathBuf,
    dest: PathBuf,
    cancel: Arc<AtomicBool>,
    events: Receiver<Message>,
    last: Option<unpack::Progress>,
}

impl UnpackJob {
    /// Запускает распаковку; окно `ctx` перерисовывается по ходу.
    #[must_use]
    pub fn start(installer: PathBuf, dest: PathBuf, ctx: egui::Context) -> Self {
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = channel();
        let (from, to, stop) = (installer.clone(), dest.clone(), Arc::clone(&cancel));
        std::thread::spawn(move || {
            let mut on_progress = |progress: &unpack::Progress| {
                let _ = tx.send(Message::Progress(progress.clone()));
                ctx.request_repaint();
                !stop.load(Ordering::Relaxed)
            };
            let outcome = match unpack::unpack(&from, &to, &mut on_progress) {
                Ok(summary) => Outcome::Done {
                    dest: to.clone(),
                    report: report(&summary, &to),
                },
                Err(error) => {
                    Outcome::Failed(format!("Не распаковано ({}): {error}", from.display()))
                }
            };
            let _ = tx.send(Message::Finished(outcome));
            ctx.request_repaint();
        });
        Self {
            installer,
            dest,
            cancel,
            events: rx,
            last: None,
        }
    }

    /// Забирает события потока; `Some` — распаковка кончилась.
    pub fn poll(&mut self) -> Option<Outcome> {
        loop {
            match self.events.try_recv() {
                Ok(Message::Progress(progress)) => self.last = Some(progress),
                Ok(Message::Finished(outcome)) => return Some(outcome),
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => {
                    return Some(Outcome::Failed("Распаковка прервалась.".into()))
                }
            }
        }
    }

    /// Полоса хода и «Отмена».
    pub fn show(&self, ui: &mut egui::Ui) {
        let name = self
            .installer
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        ui.label(format!("Распаковка {name} → {}", self.dest.display()));
        let (fraction, file) = match &self.last {
            Some(p) if p.total > 0 => (p.done as f32 / p.total as f32, p.file.as_str()),
            _ => (0.0, ""),
        };
        ui.add(
            egui::ProgressBar::new(fraction)
                .show_percentage()
                .text(file),
        );
        let cancelling = self.cancel.load(Ordering::Relaxed);
        if ui
            .add_enabled(!cancelling, egui::Button::new("Отмена"))
            .clicked()
        {
            self.cancel.store(true, Ordering::Relaxed);
        }
    }
}

/// Строка итога: сколько записано, что за игра.
#[must_use]
pub fn report(summary: &unpack::Summary, dest: &Path) -> String {
    let game = options::detect_game(dest);
    format!(
        "Распаковано: {} файлов, {} МБ ({}); игра: {game}.",
        summary.files,
        summary.bytes / (1 << 20),
        summary.format
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_folder_is_used_as_is_otherwise_a_subfolder() {
        let base =
            std::env::temp_dir().join(format!("kdrport-unpack-target-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let installer = Path::new("/dl/ParadiseCrackedSetup_rus_1.8.0.exe");
        assert_eq!(unpack_target(&base, installer), base);
        assert_eq!(
            unpack_target(&base.join("new"), installer),
            base.join("new")
        );
        std::fs::write(base.join("x.txt"), b"x").unwrap();
        assert_eq!(
            unpack_target(&base, installer),
            base.join("ParadiseCrackedSetup_rus_1.8.0")
        );
    }
}
