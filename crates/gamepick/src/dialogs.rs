//! Диалог привязан к окну eframe. На macOS блокирующий runModal внутри обработчика
//! winit при растягивании панели может повторно вызвать тот же обработчик и уронить процесс.
use crate::{egui, unpacking::unpack_target};
use rfd::AsyncFileDialog;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};

/// Подтверждённый выбор. При отмене на любом шаге действия нет.
#[derive(Debug, PartialEq, Eq)]
pub enum Selection {
    Game(PathBuf),
    Unpack { installer: PathBuf, dest: PathBuf },
}

/// Не больше одного диалога (или пары «установщик → папка») на окно.
#[derive(Default)]
pub struct Dialogs {
    pending: Option<Pin<Box<dyn Future<Output = Option<Selection>>>>>,
}

struct Repaint(egui::Context);

impl Wake for Repaint {
    fn wake(self: Arc<Self>) {
        self.0.request_repaint();
    }
}

impl Dialogs {
    #[must_use]
    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }

    pub fn pick_game(&mut self, frame: &eframe::Frame) {
        let dialog = AsyncFileDialog::new()
            .set_parent(frame)
            .set_title("Папка с игрой");
        self.start(async move {
            let folder = dialog.pick_folder().await?;
            Some(Selection::Game(folder.path().to_owned()))
        });
    }

    pub fn pick_installer(&mut self, frame: &eframe::Frame) {
        let dialog = AsyncFileDialog::new().set_parent(frame);
        self.start(async move {
            let installer = dialog
                .clone()
                .set_title("Файл установщика игры")
                .add_filter("Установщик или архив", &["exe", "EXE", "zip", "ZIP"])
                .add_filter("Все файлы", &["*"])
                .pick_file()
                .await?;
            let folder = dialog
                .set_title("Куда распаковать игру")
                .pick_folder()
                .await?;
            Some(Selection::Unpack {
                installer: installer.path().to_owned(),
                dest: unpack_target(folder.path(), installer.path()),
            })
        });
    }

    fn start(&mut self, task: impl Future<Output = Option<Selection>> + 'static) {
        if !self.busy() {
            self.pending = Some(Box::pin(task));
        }
    }

    /// Вызывать в кадре нажатия и следующих кадрах. Сами панели открываются на
    /// главном потоке; по ответу системы будим egui, не перерисовывая окно в цикле.
    pub fn poll(&mut self, ctx: &egui::Context) -> Option<Selection> {
        let task = self.pending.as_mut()?;
        let waker = Waker::from(Arc::new(Repaint(ctx.clone())));
        match task.as_mut().poll(&mut Context::from_waker(&waker)) {
            Poll::Pending => None,
            Poll::Ready(result) => {
                self.pending = None;
                // В этом кадре кнопки ещё отключены, в том числе при отмене.
                ctx.request_repaint();
                result
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::{poll_fn, ready};

    #[test]
    fn pending_dialog_yields_to_ui_and_delivers_one_result() {
        let ctx = egui::Context::default();
        let mut dialogs = Dialogs::default();
        let mut first = true;
        dialogs.start(poll_fn(move |cx| {
            if std::mem::take(&mut first) {
                cx.waker().wake_by_ref();
                Poll::Pending
            } else {
                Poll::Ready(Some(Selection::Game("game".into())))
            }
        }));
        assert_eq!(dialogs.poll(&ctx), None);
        assert!(dialogs.busy());
        dialogs.start(ready(None)); // повторное нажатие не вытесняет первый выбор
        assert_eq!(dialogs.poll(&ctx), Some(Selection::Game("game".into())));
        assert!(!dialogs.busy());
        assert_eq!(dialogs.poll(&ctx), None);
    }

    #[test]
    fn first_run_picker_starts_unpack_after_cancel_and_reopen() {
        let ctx = egui::Context::default();
        let frame = eframe::Frame::_new_kittest();
        let mut picker = crate::Picker::new(options::game_dir::Lookup::NotFound);
        let draw = |picker: &mut crate::Picker| {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                assert_eq!(picker.show(ui, &frame), None);
            });
            output.textures_delta.clear();
        };
        picker.dialogs.start(ready(None));
        draw(&mut picker);
        assert!(!picker.dialogs.busy());
        assert!(picker.job.is_none());

        // Несуществующий файл: проверяем передачу задания, не распаковывая данные.
        picker.dialogs.start(ready(Some(Selection::Unpack {
            installer: PathBuf::new(),
            dest: PathBuf::new(),
        })));
        draw(&mut picker);
        assert!(picker.job.is_some());
        assert!(!picker.dialogs.busy());
    }
}
