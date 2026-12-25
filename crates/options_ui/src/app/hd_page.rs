//! Вкладка «HD-ресурсы»: статус HD-пака открытой установки, «Скачать и установить» (с ходом и
//! отменой), «Удалить», «Проверить обновления» и диагностика — какие HD-слои видит игра. Сеть и
//! распаковка — в фоновом потоке (`crate::hd::job`), окно только забирает ход раз в кадр.
//!
//! Связь с опцией `port.hd_art`: без пака она недоступна (подсказка ведёт сюда), после установки
//! включается, после удаления выключается — и сразу сохраняется.
use super::{rows, OptionsApp};
use crate::hd::archive::{self, Installed};
use crate::hd::job::{HdJob, Outcome, Stage};
use crate::hd::{self, Manifest};
use crate::theme;
use eframe::egui::{self, RichText};
use options::catalog::Value;
use options::GameKind;
use std::path::PathBuf;

/// Опция HD-картинок и роликов (зеркало `kdgame::core::config::HD_ART_KEY`).
pub(crate) const HD_ART_KEY: &str = "port.hd_art";
/// Подсказка у недоступной опции `port.hd_art`.
pub(crate) const HD_MISSING_HINT: &str = "Скачайте HD-ресурсы на вкладке «HD-ресурсы».";

/// Состояние вкладки.
pub struct HdPage {
    root: PathBuf,
    game: GameKind,
    /// Паки на диске: сначала каталог игры, затем папка пользователя.
    installed: Vec<Installed>,
    /// Манифест с последней проверки.
    latest: Option<Manifest>,
    job: Option<HdJob>,
    /// Вторая ступень «Удалить» («Точно удалить?»).
    confirm_remove: bool,
    /// Итог последнего действия: текст и «это ошибка».
    note: Option<(String, bool)>,
}

impl HdPage {
    #[must_use]
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            game: GameKind::Unknown,
            installed: Vec::new(),
            latest: None,
            job: None,
            confirm_remove: false,
            note: None,
        }
    }

    /// Игра открытой установки (определяется хозяином окна один раз).
    pub fn set_game(&mut self, game: GameKind) {
        self.game = game;
        self.refresh();
    }

    /// Перечитать, что лежит на диске.
    pub fn refresh(&mut self) {
        self.installed = if self.game == GameKind::Unknown {
            Vec::new()
        } else {
            archive::find_installed(&archive::candidate_roots(&self.root), self.game.id())
        };
    }

    /// Есть ли у установки HD-файлы (поставленные окном или вручную).
    #[must_use]
    pub fn has_layer(&self) -> bool {
        !self.installed.is_empty()
    }

    /// Пак, который возьмёт игра: каталог игры сильнее папки пользователя.
    fn effective(&self) -> Option<&Installed> {
        self.installed
            .iter()
            .find(|item| !item.user_layer)
            .or_else(|| self.installed.first())
    }

    /// Версия, до которой можно обновиться: версия пака этой игры в манифесте, если она новее
    /// установленной (или файлы без метки версии). Выпуск пака другой игры обновления не даёт.
    fn update_to(&self) -> Option<&str> {
        let current = self.effective().and_then(|item| item.version.as_deref());
        self.latest.as_ref()?.update_for(self.game.id(), current)
    }

    /// Строка статуса.
    #[must_use]
    pub fn status_line(&self) -> String {
        if self.game == GameKind::Unknown {
            return "Игра не узнана: HD-ресурсы есть для «Код Доступа: Рай» (ремастер и 1.8) и «Власти Закона».".to_owned();
        }
        let base = match self.effective() {
            None => "Не установлено".to_owned(),
            Some(item) => {
                let place = if item.user_layer {
                    "в папке пользователя"
                } else {
                    "в папке игры"
                };
                match &item.version {
                    Some(version) => format!(
                        "Установлено, версия {version} ({} файлов, {place})",
                        item.files
                    ),
                    None => format!(
                        "Найдены HD-файлы, положенные вручную ({} файлов, {place})",
                        item.files
                    ),
                }
            }
        };
        match (self.update_to(), self.effective()) {
            (Some(version), Some(_)) => format!("{base}. Доступно обновление до {version}"),
            (Some(version), None) => {
                let size = self
                    .latest
                    .as_ref()
                    .and_then(|m| m.pack_for(self.game.id()))
                    .map(|pack| format!(", {}", hd::format_bytes(pack.total_size())))
                    .unwrap_or_default();
                format!("{base}. Доступна версия {version}{size}")
            }
            _ => base,
        }
    }
}

impl OptionsApp {
    /// Забрать ход и итог фоновой задачи HD (раз в кадр, на любой вкладке).
    pub(super) fn poll_hd(&mut self) {
        if let Some(outcome) = self.hd.job.as_mut().and_then(HdJob::poll) {
            self.hd.job = None;
            self.finish_hd(outcome);
        }
    }

    /// Итог задачи: статус, сообщение; установка включает `port.hd_art` и сохраняет настройки.
    pub(super) fn finish_hd(&mut self, outcome: Outcome) {
        self.hd.note = Some(match outcome {
            Outcome::Checked(manifest) => {
                let text = match manifest.pack_for(self.hd.game.id()) {
                    None => format!(
                        "В выпуске HD-ресурсов {} пака для этой игры нет.",
                        manifest.version
                    ),
                    Some(_) => {
                        self.hd.latest = Some(manifest);
                        match self.hd.update_to() {
                            Some(version) if self.hd.has_layer() => {
                                format!("Доступно обновление до {version}.")
                            }
                            Some(version) => format!("Доступна версия {version}."),
                            None => "Установлена последняя версия.".to_owned(),
                        }
                    }
                };
                (text, false)
            }
            Outcome::Installed {
                version,
                files,
                root,
            } => {
                self.hd.refresh();
                self.set_hd_art(true);
                (
                    format!(
                        "HD-ресурсы {version} установлены: {files} файлов в {}. Опция «HD-картинки и ролики» включена.",
                        self.shown(&root)
                    ),
                    false,
                )
            }
            Outcome::Cancelled => (
                "Остановлено. «Скачать и установить» продолжит скачивание с того же места."
                    .to_owned(),
                false,
            ),
            Outcome::Failed(reason) => (reason, true),
        });
    }

    /// Ставит `port.hd_art` и сразу сохраняет настройки (вместе с прочими несохранёнными правками).
    fn set_hd_art(&mut self, on: bool) {
        if self.settings.flag(HD_ART_KEY) != on {
            self.settings.set(HD_ART_KEY, Value::Int(i64::from(on)));
            self.save();
        }
    }

    /// Удалить поставленные окном паки (из обоих мест) и выключить `port.hd_art`, если файлов не осталось.
    pub(super) fn remove_hd(&mut self) {
        let game = self.hd.game.id();
        let mut errors = Vec::new();
        let mut removed = 0;
        for item in self.hd.installed.clone() {
            if item.version.is_none() {
                continue;
            }
            match archive::remove(&item.root, game) {
                Ok(()) => removed += 1,
                Err(error) => errors.push(error),
            }
        }
        self.hd.refresh();
        if !self.hd.has_layer() {
            self.set_hd_art(false);
        }
        self.hd.note = Some(if errors.is_empty() {
            (
                if removed > 0 {
                    "HD-ресурсы удалены, опция «HD-картинки и ролики» выключена.".to_owned()
                } else {
                    "Удалять нечего.".to_owned()
                },
                false,
            )
        } else {
            (errors.join("; "), true)
        });
    }

    pub(super) fn hd_page(&mut self, ui: &mut egui::Ui) {
        ui.heading("HD-ресурсы");
        rows::hint(
            ui,
            "Интерфейс в 4× и ролики в 2× — отдельная загрузка (несколько сотен мегабайт на игру), в установщик порта не входит.",
        );
        ui.add_space(6.0);
        let mut table = rows::Table::new();
        table.header(ui, "Открытая установка");
        let game_known = self.hd.game != GameKind::Unknown;
        table.row(ui, |ui| {
            ui.label(format!(
                "{} — {}",
                self.hd.game.short_title(),
                super::folder_name(&self.root)
            ));
            ui.label(RichText::new(self.hd.status_line()).strong());
        });
        let idle = self.hd.job.is_none();
        let can_remove = self.hd.installed.iter().any(|item| item.version.is_some());
        let mut start_install = false;
        let mut start_check = false;
        let mut remove = false;
        table.row(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                let install_label = match self.hd.update_to() {
                    Some(version) if self.hd.has_layer() => format!("Обновить до {version}"),
                    _ => "Скачать и установить".to_owned(),
                };
                if ui
                    .add_enabled(idle && game_known, egui::Button::new(install_label))
                    .clicked()
                {
                    start_install = true;
                }
                if ui
                    .add_enabled(
                        idle && game_known,
                        egui::Button::new("Проверить обновления"),
                    )
                    .clicked()
                {
                    start_check = true;
                }
                if self.hd.confirm_remove {
                    if ui
                        .add_enabled(idle, egui::Button::new("Точно удалить?"))
                        .clicked()
                    {
                        remove = true;
                        self.hd.confirm_remove = false;
                    }
                    if ui.button("Нет").clicked() {
                        self.hd.confirm_remove = false;
                    }
                } else if ui
                    .add_enabled(idle && can_remove, egui::Button::new("Удалить"))
                    .on_disabled_hover_text(
                        "Удалить можно только HD-файлы, поставленные этим окном.",
                    )
                    .clicked()
                {
                    self.hd.confirm_remove = true;
                }
            });
            if let Some(job) = &self.hd.job {
                ui.add_space(4.0);
                show_progress(ui, job);
            }
            if let Some((text, is_error)) = &self.hd.note {
                let color = if *is_error {
                    egui::Color32::LIGHT_RED
                } else {
                    egui::Color32::from_rgb(120, 200, 120)
                };
                ui.add(egui::Label::new(RichText::new(text).color(color)).wrap());
            }
        });
        let repaint = {
            let ctx = ui.ctx().clone();
            move || ctx.request_repaint()
        };
        if start_install {
            self.hd.note = None;
            self.hd.job = Some(HdJob::install(
                self.root.clone(),
                self.hd.game.id().to_owned(),
                repaint,
            ));
        } else if start_check {
            self.hd.note = None;
            self.hd.job = Some(HdJob::check(repaint));
        } else if remove {
            self.remove_hd();
        }
        self.hd_diagnostics(ui, &mut table);
    }

    /// Диагностика: какие HD-слои найдены и откуда берётся список паков.
    fn hd_diagnostics(&self, ui: &mut egui::Ui, table: &mut rows::Table) {
        table.header(ui, "Диагностика");
        rows::hint(
            ui,
            "Слои HD по возрастанию силы: папка пользователя, затем папка игры (kdrport_hd). Игра пишет найденный слой в журнал запуска строкой «HD-слой: …».",
        );
        let game = self.hd.game.id();
        for (root, user_layer) in archive::candidate_roots(&self.root).into_iter().rev() {
            let dir = root.join(game);
            let found = self
                .hd
                .installed
                .iter()
                .find(|item| item.root == root)
                .map_or_else(
                    || "нет".to_owned(),
                    |item| match &item.version {
                        Some(version) => format!("версия {version}, {} файлов", item.files),
                        None => format!("без метки версии, {} файлов", item.files),
                    },
                );
            let backup = dir.with_extension("backup");
            if backup.exists() {
                ui.label(format!(
                    "Резервная копия прежнего HD-пака: {}",
                    backup.display()
                ));
            }
            let place = if user_layer {
                "Папка пользователя"
            } else {
                "Папка игры"
            };
            table.row(ui, |ui| {
                ui.label(format!("{place}: {found}"));
                ui.label(
                    RichText::new(dir.display().to_string())
                        .monospace()
                        .weak()
                        .small(),
                );
            });
        }
        let url = hd::net::manifest_url();
        let custom = url != hd::net::DEFAULT_MANIFEST_URL;
        table.row(ui, |ui| {
            ui.label(if custom {
                format!("Список паков (подменён {}):", hd::net::MANIFEST_URL_ENV)
            } else {
                "Список паков:".to_owned()
            });
            ui.label(RichText::new(url).monospace().weak().small());
        });
        if self.show_all {
            ui.label(
                RichText::new(format!(
                    "{HD_ART_KEY}  ·  {}  ·  {}",
                    hd::net::MANIFEST_URL_ENV,
                    hd::net::TOKEN_ENV
                ))
                .monospace()
                .weak()
                .small(),
            );
        }
    }
}

/// Полоса хода, подпись этапа и «Отмена».
fn show_progress(ui: &mut egui::Ui, job: &HdJob) {
    let progress = job.progress();
    let (fraction, text) = match progress {
        Some(p) if p.total > 0 => {
            let fraction = (p.done as f64 / p.total as f64).clamp(0.0, 1.0) as f32;
            let amount = if p.stage == Stage::Unpack {
                format!("{} из {} файлов", p.done, p.total)
            } else {
                format!(
                    "{} из {}",
                    hd::format_bytes(p.done),
                    hd::format_bytes(p.total)
                )
            };
            (
                fraction,
                format!("{}: {amount} ({:.0}%)", p.stage.title(), fraction * 100.0),
            )
        }
        Some(p) if p.stage == Stage::Unpack => {
            (0.0, format!("{}: {} файлов", p.stage.title(), p.done))
        }
        Some(p) => (0.0, format!("{}…", p.stage.title())),
        None if job.installing => (0.0, "Подготовка…".to_owned()),
        None => (0.0, "Проверка выпуска…".to_owned()),
    };
    ui.horizontal(|ui| {
        if job.installing {
            let width = (ui.available_width() - 110.0).max(120.0);
            ui.add(
                egui::ProgressBar::new(fraction)
                    .desired_width(width)
                    .text(text),
            );
            let cancel = if job.cancelling() {
                "Отменяется…"
            } else {
                "Отмена"
            };
            if ui
                .add_enabled(!job.cancelling(), egui::Button::new(cancel))
                .clicked()
            {
                job.cancel();
            }
        } else {
            ui.spinner();
            ui.label(RichText::new(text).color(theme::MUTED));
        }
    });
}
