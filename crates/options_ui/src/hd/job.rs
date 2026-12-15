//! Фоновые задачи вкладки «HD-ресурсы»: проверка обновлений (только манифест) и установка
//! (манифест → скачивание → sha256 → распаковка). Поток шлёт ход и итог в канал, окно забирает их
//! раз в кадр ([`HdJob::poll`]) и не ждёт сеть.
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::Arc;

use super::archive::{self, Unpacked};
use super::net::{self, Fetched};
use super::Manifest;

/// Этап установки.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Manifest,
    Download,
    Verify,
    Unpack,
}

impl Stage {
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Manifest => "Проверка выпуска",
            Self::Download => "Скачивание",
            Self::Verify => "Проверка контрольной суммы",
            Self::Unpack => "Распаковка",
        }
    }
}

/// Ход: этап, сделано и всего (байты, а на распаковке — файлы; `total` 0 — неизвестно).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub stage: Stage,
    pub done: u64,
    pub total: u64,
}

/// Итог задачи.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Проверка: свежий манифест.
    Checked(Manifest),
    /// Пак поставлен: версия пака, файлов, куда.
    Installed {
        version: String,
        files: usize,
        root: PathBuf,
    },
    Cancelled,
    Failed(String),
}

enum Message {
    Progress(Progress),
    Finished(Outcome),
}

/// Идущая задача.
pub struct HdJob {
    cancel: Arc<AtomicBool>,
    events: Receiver<Message>,
    last: Option<Progress>,
    /// Это установка (а не проверка): у неё есть полоса хода и «Отмена».
    pub installing: bool,
}

impl HdJob {
    /// Проверка обновлений: скачать манифест. `repaint` зовётся после каждого события.
    #[must_use]
    pub fn check(repaint: impl Fn() + Send + 'static) -> Self {
        Self::spawn(false, repaint, move |_, _| match net::fetch_manifest() {
            Ok(manifest) => Outcome::Checked(manifest),
            Err(error) => Outcome::Failed(format!("Проверка не удалась: {error}")),
        })
    }

    /// Установка пака игры `game` (метка `kdr`/`pc18`/`vz`) для установки `game_root`.
    #[must_use]
    pub fn install(game_root: PathBuf, game: String, repaint: impl Fn() + Send + 'static) -> Self {
        Self::spawn(true, repaint, move |cancel, send| {
            match install(&game_root, &game, cancel, send) {
                Ok(outcome) => outcome,
                Err(error) => Outcome::Failed(format!("HD-ресурсы не установлены: {error}")),
            }
        })
    }

    fn spawn(
        installing: bool,
        repaint: impl Fn() + Send + 'static,
        work: impl FnOnce(&AtomicBool, &mut dyn FnMut(Progress)) -> Outcome + Send + 'static,
    ) -> Self {
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx): (Sender<Message>, Receiver<Message>) = channel();
        let stop = Arc::clone(&cancel);
        std::thread::spawn(move || {
            let mut send = |progress: Progress| {
                let _ = tx.send(Message::Progress(progress));
                repaint();
            };
            let outcome = work(&stop, &mut send);
            let _ = tx.send(Message::Finished(outcome));
            repaint();
        });
        Self {
            cancel,
            events: rx,
            last: None,
            installing,
        }
    }

    /// Забирает события потока; `Some` — задача кончилась.
    pub fn poll(&mut self) -> Option<Outcome> {
        loop {
            match self.events.try_recv() {
                Ok(Message::Progress(progress)) => self.last = Some(progress),
                Ok(Message::Finished(outcome)) => return Some(outcome),
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => {
                    return Some(Outcome::Failed("Задача прервалась.".to_owned()))
                }
            }
        }
    }

    /// Последний ход.
    #[must_use]
    pub fn progress(&self) -> Option<Progress> {
        self.last
    }

    /// Попросить остановиться (скачанное остаётся для докачки).
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    #[must_use]
    pub fn cancelling(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

/// [`install`] без потока и с итогом как у задачи (тесты).
#[cfg(test)]
pub(crate) fn install_for_test(
    game_root: &Path,
    game: &str,
    cancel: &AtomicBool,
    send: &mut dyn FnMut(Progress),
) -> Outcome {
    install(game_root, game, cancel, send).unwrap_or_else(Outcome::Failed)
}

/// Вся установка в потоке.
fn install(
    game_root: &Path,
    game: &str,
    cancel: &AtomicBool,
    send: &mut dyn FnMut(Progress),
) -> Result<Outcome, String> {
    send(Progress {
        stage: Stage::Manifest,
        done: 0,
        total: 0,
    });
    let manifest = net::fetch_manifest()?;
    let pack = manifest
        .pack_for(game)
        .ok_or_else(|| format!("в выпуске {} нет пака для этой игры", manifest.version))?;
    let root = options::paths::hd_install_root(game_root).ok_or_else(|| {
        "некуда ставить: в каталог игры писать нельзя, а папка пользователя недоступна".to_owned()
    })?;
    let parts = pack.downloads();
    let total = pack.total_size();
    let mut paths = Vec::with_capacity(parts.len());
    let mut before = 0u64;
    for part in &parts {
        let path = root.join(format!("{}.part", part.file));
        let fetched = net::download(&part.url, &path, part.size, cancel, &mut |bytes| {
            send(Progress {
                stage: Stage::Download,
                done: before + bytes,
                total,
            });
        })?;
        if fetched == Fetched::Cancelled {
            return Ok(Outcome::Cancelled);
        }
        before += std::fs::metadata(&path).map_or(part.size, |meta| meta.len());
        paths.push(path);
    }
    // Суммы: каждой части, затем (если задана и частей несколько) всей склейки.
    let mut checked = 0u64;
    for (part, path) in parts.iter().zip(&paths) {
        let sum = archive::sha256_files(std::slice::from_ref(path), &mut |bytes| {
            send(Progress {
                stage: Stage::Verify,
                done: checked + bytes,
                total,
            });
        })
        .map_err(|error| net::disk_error(path, &error))?;
        if !archive::sha256_matches(&sum, &part.sha256) {
            let _ = std::fs::remove_file(path);
            return Err(format!(
                "контрольная сумма «{}» не сошлась — файл повреждён при скачивании и удалён, нажмите «Скачать и установить» ещё раз",
                part.file
            ));
        }
        checked += std::fs::metadata(path).map_or(0, |meta| meta.len());
    }
    if !pack.parts.is_empty() && !pack.sha256.is_empty() {
        let sum = archive::sha256_files(&paths, &mut |_| {})
            .map_err(|error| net::disk_error(&root, &error))?;
        if !archive::sha256_matches(&sum, &pack.sha256) {
            for path in &paths {
                let _ = std::fs::remove_file(path);
            }
            return Err(
                "контрольная сумма склеенного архива не сошлась — части удалены, скачайте ещё раз"
                    .to_owned(),
            );
        }
    }
    if cancel.load(Ordering::Relaxed) {
        return Ok(Outcome::Cancelled);
    }
    let mut progress = |files: usize| {
        send(Progress {
            stage: Stage::Unpack,
            done: files as u64,
            total: pack.files,
        })
    };
    let unpacked = if pack.layers.is_empty() {
        let mut reader: Box<dyn Read> = Box::new(std::io::empty());
        for path in &paths {
            let file = std::fs::File::open(path).map_err(|error| net::disk_error(path, &error))?;
            reader = Box::new(reader.chain(file));
        }
        archive::unpack(reader, &root, game, &pack.version, cancel, &mut progress)?
    } else {
        archive::unpack_layers(&paths, &root, game, &pack.version, cancel, &mut progress)?
    };
    let files = match unpacked {
        Unpacked::Done(files) => files,
        Unpacked::Cancelled => return Ok(Outcome::Cancelled),
    };
    for path in &paths {
        let _ = std::fs::remove_file(path);
    }
    // Прежняя копия в другом корне (каталог игры ↔ папка пользователя) больше не нужна.
    for (other, _) in archive::candidate_roots(game_root) {
        if other != root && archive::read_version(&other.join(game)).is_some() {
            let _ = archive::remove(&other, game);
        }
    }
    Ok(Outcome::Installed {
        version: pack.version.clone(),
        files,
        root,
    })
}
