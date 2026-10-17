//! Окно `Options`: вкладки по смыслу, «Показать все опции», кнопки ОК/Применить/Отмена/Запуск игры.
//!
//! Набор опций и их границы — из каталога (`options::catalog`), UI ничего не придумывает: что
//! попало в окно, определяет каталог (основные видны всегда, редкие и устаревшие — при
//! «Показать все опции», с именем ключа, описанием и статусом).
use crate::launcher::{self, LaunchPrefs};
use crate::theme;
use eframe::egui::{self, Color32, RichText};
use options::catalog::{self, Kind, Level, OptionDef, Status, Value, LAUNCH_FLAGS};
use options::installs::{Install, Installs};
use options::{GameKind, Keymap, ModInfo, Settings};
use std::path::{Path, PathBuf};

mod keys_page;
mod rows;
pub(crate) mod saves_page;

/// Вкладка окна.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Group(catalog::Group),
    Mods,
    Saves,
    Launch,
}

impl Tab {
    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            Tab::Group(group) => group.title(),
            Tab::Mods => "Модификации",
            Tab::Saves => "Сейвы",
            Tab::Launch => "Запуск",
        }
    }

    /// Вкладки в порядке показа; «Устаревшее» — только при «Показать все опции».
    #[must_use]
    pub fn all(show_all: bool) -> Vec<Tab> {
        let mut tabs: Vec<Tab> = catalog::Group::TABS
            .iter()
            .map(|g| Tab::Group(*g))
            .collect();
        tabs.push(Tab::Mods);
        tabs.push(Tab::Saves);
        tabs.push(Tab::Launch);
        if show_all {
            tabs.push(Tab::Group(catalog::Group::Legacy));
        }
        tabs
    }
}

/// Что делать после того, как кадр нарисован.
#[derive(Default)]
pub struct Plan {
    /// Сделать снимок окна в файл и выйти (для проверки внешнего вида без рук).
    pub screenshot: Option<PathBuf>,
    /// Секция вкладки «Сейвы», открытая сразу (`--section`).
    pub saves_section: Option<crate::saves::sections::Section>,
}

/// Общий выключатель YOLO-функций (зеркало `kdgame::core::config::YOLO_ENABLED_KEY`).
const YOLO_KEY: &str = "port.yolo.enabled";
/// Ширина и высота окна/кадра (`0` — по экрану).
const WIDTH_KEY: &str = options::port_config::WINDOW_WIDTH_KEY;
const HEIGHT_KEY: &str = options::port_config::WINDOW_HEIGHT_KEY;

/// Подпись размера в списке: `None` — «по экрану».
fn size_label(size: Option<(u32, u32)>) -> String {
    size.map_or_else(
        || "По экрану (рекомендуется)".to_owned(),
        |(w, h)| format!("{w}×{h}"),
    )
}

pub struct OptionsApp {
    root: PathBuf,
    cfg_path: PathBuf,
    /// Общий файл настроек порта (`port.*`, `options::port_config`), если перенос сделан; `None` —
    /// всё в `cfg_path`, как раньше (и в тестах).
    port_path: Option<PathBuf>,
    launcher_path: PathBuf,
    settings: Settings,
    saved: Settings,
    /// Раскладка клавиш (`keys.cfg` рядом с `system.cfg`) и её состояние на диске.
    keymap: Keymap,
    saved_keymap: Keymap,
    keys_path: PathBuf,
    /// Действие, которому сейчас ловится клавиша: `(действие, добавить к имеющимся)`.
    capturing: Option<(&'static str, bool)>,
    /// Открытая подвкладка страницы клавиш.
    keys_tab: options::keymap::Section,
    prefs: LaunchPrefs,
    saved_prefs: LaunchPrefs,
    mods: Vec<ModInfo>,
    tab: Tab,
    show_all: bool,
    message: Option<(String, bool)>,
    /// Картинки игр слева (КДР, ВЗ); `None` внутри — PNG не прочитался, на месте картинки пусто.
    logos: Option<[Option<egui::TextureHandle>; 2]>,
    plan: Plan,
    frames: u32,
    /// Редактор сейвов (вкладка «Сейвы»).
    saves: saves_page::SavesPage,
    /// Новая папка игры, выбранная в списке установок или добавленная: окно-хозяин пересоберёт настройки по ней.
    pending_root: Option<PathBuf>,
    /// Игра в открытом каталоге (подпись, если его нет в списке).
    root_game: GameKind,
    /// Версия игры открытой установки ([`options::game_version::detect_version`]).
    root_version: Option<String>,
    /// Сохранённые установки (`options::installs`) и доступна ли папка (проверяется при открытии окна).
    installs: Installs,
    available: Vec<bool>,
    /// Папка пользователя, где лежит список; `None` — список только в памяти (тесты).
    installs_dir: Option<PathBuf>,
    /// Идущая распаковка установщика («Распаковать игру из установщика…»).
    unpack_job: Option<gamepick::unpacking::UnpackJob>,
}

impl OptionsApp {
    /// Путь для показа: относительно каталога игры (абсолютные пути машины в окне не показываем).
    pub(super) fn shown(&self, path: &std::path::Path) -> String {
        path.strip_prefix(&self.root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/")
    }

    #[must_use]
    pub fn new(root: PathBuf, show_all: bool, tab: Option<Tab>, plan: Plan) -> Self {
        let cfg_path = options::config_path(Some(&root));
        // Общие настройки порта: при первом запуске — перенос из последней выбранной установки.
        let user_dir = options::game_dir::user_dir();
        if let Some(dir) = &user_dir {
            match options::port_config::migrate_in(dir, Some(&root)) {
                Ok(done) => {
                    if let Some(line) = done.describe(&options::port_config::path_in(dir)) {
                        eprintln!("kdrport-options: {line}");
                    }
                }
                Err(error) => eprintln!(
                    "kdrport-options: общие настройки порта не созданы ({error}); port.* остаются в system.cfg игры"
                ),
            }
        }
        let port_dir = options::port_config::active_dir_in(user_dir.as_deref());
        let mut app = Self::with_paths(root, cfg_path, port_dir, show_all, tab, plan);
        app.root_game = options::detect_game(&app.root);
        app.root_version = options::game_version::detect_version(&app.root, app.root_game);
        app.use_installs_dir(options::game_dir::user_dir());
        app
    }

    /// Где хранить список установок; читает его оттуда (`None` — пустой список в памяти).
    pub(crate) fn use_installs_dir(&mut self, dir: Option<PathBuf>) {
        self.installs = dir.as_deref().map(Installs::load).unwrap_or_default();
        self.available = self
            .installs
            .items()
            .iter()
            .map(|item| item.path.is_dir())
            .collect();
        self.installs_dir = dir;
    }

    /// Установки для выпадающего списка: сохранённые и (если его нет в списке) открытый каталог.
    /// Второе поле — папка сейчас доступна.
    fn install_rows(&self) -> Vec<(Install, bool)> {
        let mut rows: Vec<(Install, bool)> = self
            .installs
            .items()
            .iter()
            .cloned()
            .zip(self.available.iter().copied())
            .collect();
        if self.installs.position(&self.root).is_none() {
            rows.insert(
                0,
                (
                    Install {
                        path: self.root.clone(),
                        game: self.root_game,
                        version: self.root_version.clone(),
                    },
                    true,
                ),
            );
        }
        rows
    }

    /// Записывает выбор в список пользователя (последняя выбранная); список в памяти тоже обновляется.
    fn remember_install(&mut self, path: &Path, game: GameKind) -> std::io::Result<()> {
        match self.installs.position(path) {
            Some(index) => self.available[index] = true,
            None => self.available.push(true),
        }
        self.installs.select(path, game);
        match &self.installs_dir {
            Some(dir) => self.installs.save(dir),
            None => Ok(()),
        }
    }

    /// «Убрать из списка»: только запись в списке, файлы игры не трогаются.
    pub(crate) fn forget_install(&mut self, path: &Path) {
        let Some(index) = self.installs.position(path) else {
            return;
        };
        self.installs.remove(path);
        self.available.remove(index);
        let saved = match &self.installs_dir {
            Some(dir) => self.installs.save(dir),
            None => Ok(()),
        };
        self.message = Some(match saved {
            Ok(()) => (format!("Убрано из списка: {}", folder_name(path)), false),
            Err(error) => (format!("Список установок не сохранён: {error}"), true),
        });
    }

    /// То же с явным путём `system.cfg` и без общего файла порта (тесты не трогают настоящий файл игры).
    #[cfg(test)]
    #[must_use]
    pub fn with_config_path(
        root: PathBuf,
        cfg_path: PathBuf,
        show_all: bool,
        tab: Option<Tab>,
        plan: Plan,
    ) -> Self {
        Self::with_paths(root, cfg_path, None, show_all, tab, plan)
    }

    /// Явные пути: `system.cfg` игры и папка общих файлов порта (`port.cfg`, `keys.cfg`,
    /// `launcher.cfg`); `port_dir` `None` — всё рядом с `system.cfg` игры.
    #[must_use]
    pub fn with_paths(
        root: PathBuf,
        cfg_path: PathBuf,
        port_dir: Option<PathBuf>,
        show_all: bool,
        tab: Option<Tab>,
        plan: Plan,
    ) -> Self {
        let port_path = port_dir.as_deref().map(options::port_config::path_in);
        let shared_dir = port_dir.unwrap_or_else(|| cfg_path.with_file_name(""));
        let launcher_path = shared_dir.join(options::port_config::LAUNCHER_FILE);
        let settings = Settings::load_split(&cfg_path, port_path.as_deref());
        let keys_path = shared_dir.join(options::keymap::FILE_NAME);
        let keymap = Keymap::load(&keys_path);
        let prefs = LaunchPrefs::load(&launcher_path);
        let mods = options::scan_mods(&root.to_string_lossy());
        let mut saves = saves_page::SavesPage::new(root.clone());
        if let Some(section) = plan.saves_section {
            saves.editor.set_section(section);
        }
        Self {
            root,
            cfg_path,
            port_path,
            launcher_path,
            saved: settings.clone(),
            settings,
            saved_keymap: keymap.clone(),
            keymap,
            keys_path,
            capturing: None,
            keys_tab: options::keymap::Section::Squad,
            saved_prefs: prefs.clone(),
            prefs,
            mods,
            tab: tab.unwrap_or(Tab::Group(catalog::Group::Video)),
            show_all,
            message: None,
            pending_root: None,
            root_game: GameKind::Unknown,
            root_version: None,
            installs: Installs::default(),
            available: Vec::new(),
            installs_dir: None,
            unpack_job: None,
            logos: None,
            plan,
            frames: 0,
            saves,
        }
    }

    fn dirty(&self) -> bool {
        self.settings != self.saved
            || self.keymap != self.saved_keymap
            || self.prefs != self.saved_prefs
    }

    fn save(&mut self) -> bool {
        // Файл раскладки пишется только при изменении: у кого клавиши по умолчанию, лишнего файла не появляется.
        // Слияние: пишутся только ключи, изменённые в окне; запись игры за время, пока окно было открыто, не затирается.
        let result = self
            .settings
            .save_split(&self.cfg_path, self.port_path.as_deref(), &self.saved)
            .map(|merged| {
                self.settings = merged.clone();
                self.saved = merged;
            })
            .and_then(|()| {
                if self.keymap == self.saved_keymap {
                    Ok(())
                } else {
                    self.keymap.save(&self.keys_path)
                }
            })
            .and_then(|()| self.prefs.save(&self.launcher_path));
        match result {
            Ok(()) => {
                self.saved_keymap = self.keymap.clone();
                self.saved_prefs = self.prefs.clone();
                let shared = self
                    .port_path
                    .as_ref()
                    .map(|path| format!(" и {} (общие настройки порта)", folder_name(path)))
                    .unwrap_or_default();
                self.message = Some((
                    format!("Сохранено: {}{shared}", self.shown(&self.cfg_path)),
                    false,
                ));
                true
            }
            Err(error) => {
                self.message = Some((format!("Не удалось сохранить: {error}"), true));
                false
            }
        }
    }

    /// Картинки игр слева: КДР (из `Options.exe` ремастера) и «Власть Закона» (из стартового окна
    /// `StartUp.exe` ВЗ: `Launcher/images`) — обе вшиты в программу, из каталога игры ничего не читается.
    fn logo_textures(&mut self, ctx: &egui::Context) -> [egui::TextureId; 2] {
        if self.logos.is_none() {
            let load = |name: &str, bytes: &[u8]| {
                decode_png(bytes)
                    .map(|image| ctx.load_texture(name, image, egui::TextureOptions::LINEAR))
            };
            self.logos = Some([
                load("logo_kdr", include_bytes!("../assets/logo.png")),
                load("logo_vz", include_bytes!("../assets/vz_logo.png")),
            ]);
        }
        let ids = self.logos.as_ref().map(|[kdr, vz]| {
            [kdr, vz].map(|t| {
                t.as_ref()
                    .map_or(egui::TextureId::default(), egui::TextureHandle::id)
            })
        });
        ids.unwrap_or_default()
    }

    fn side_panel(&mut self, ui: &mut egui::Ui) {
        let [kdr, vz] = self.logo_textures(ui.ctx());
        ui.add_space(8.0);
        // Две картинки рядом в пропорциях 93×302; по высоте окна уменьшаются, чтобы вкладки поместились.
        let tabs = Tab::all(self.show_all);
        let gap = 6.0;
        let tabs_height = tabs.len() as f32 * (theme::SIZE_TAB + 20.0) + 34.0;
        let by_width = (ui.available_width() - gap) / 2.0;
        let by_height = (ui.available_height() - tabs_height) * 93.0 / 302.0;
        let width = by_width.min(by_height).max(40.0);
        let size = egui::vec2(width, width * 302.0 / 93.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            ui.add_space(((ui.available_width() - 2.0 * width - gap) / 2.0).max(0.0));
            ui.image(egui::load::SizedTexture::new(kdr, size))
                .on_hover_text("Код Доступа: РАЙ");
            ui.image(egui::load::SizedTexture::new(vz, size))
                .on_hover_text("Власть Закона: Полицейские истории");
        });
        ui.add_space(10.0);
        egui::ScrollArea::vertical()
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for tab in tabs {
                    if ui
                        .selectable_label(
                            self.tab == tab,
                            RichText::new(tab.title()).size(theme::SIZE_TAB),
                        )
                        .clicked()
                    {
                        self.tab = tab;
                    }
                }
            });
    }

    fn bottom_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if let Some(outcome) = self
            .unpack_job
            .as_mut()
            .and_then(gamepick::unpacking::UnpackJob::poll)
        {
            self.unpack_job = None;
            self.finish_unpack(outcome);
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.show_all, "Показать все опции")
                .on_hover_text("Редкие и служебные опции, с именами ключей.");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(options::links::version_line()).weak().small());
                link(ui, "GitHub", options::links::GITHUB_URL);
            });
        });
        if let Some((text, is_error)) = &self.message {
            let color = if *is_error {
                Color32::LIGHT_RED
            } else {
                Color32::from_rgb(120, 200, 120)
            };
            ui.add(egui::Label::new(RichText::new(text).color(color).small()).wrap());
        }
        ui.add_space(4.0);
        // Установка, которую открывает окно и запускает «Запуск игры»: выбор и её кнопки — одной группой.
        egui::Frame::group(ui.style())
            .inner_margin(egui::Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                self.install_picker(ui);
                if let Some(job) = &self.unpack_job {
                    ui.add_space(4.0);
                    job.show(ui);
                }
            });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let launch = egui::Button::new(
                RichText::new("Запуск игры")
                    .size(theme::SIZE_TAB)
                    .strong()
                    .color(Color32::WHITE),
            )
            .fill(theme::ACCENT)
            .min_size(egui::vec2(180.0, 34.0));
            if ui.add(launch).clicked() && self.save() {
                // Запущенная установка — последняя выбранная: с неё же начнёт `kdrport` без окна настроек.
                let root = self.root.clone();
                if let Err(error) = self.remember_install(&root, self.root_game) {
                    eprintln!("kdrport-options: список установок не сохранён: {error}");
                }
                match launcher::launch(&self.root, &self.prefs) {
                    Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                    Err(error) => self.message = Some((error, true)),
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let size = egui::vec2(96.0, 30.0);
                if ui.add(egui::Button::new("Отмена").min_size(size)).clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                if ui
                    .add_enabled(self.dirty(), egui::Button::new("Применить").min_size(size))
                    .clicked()
                {
                    self.save();
                }
                if ui.add(egui::Button::new("ОК").min_size(size)).clicked() && self.save() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
        });
        ui.add_space(8.0);
    }

    /// Готовые размеры окна: «По экрану» (умолчание), список типовых и размера монитора; выбор ставит ширину и высоту разом.
    fn window_size_picker(&mut self, ui: &mut egui::Ui) {
        let monitor = ui
            .ctx()
            .input(|input| input.viewport().monitor_size)
            .map(|size| (size.x.round() as u32, size.y.round() as u32));
        let current = self.window_size();
        let choices = options::window_size_choices(monitor, current.unwrap_or((1600, 1200)));
        let mut picked = current;
        let (label_w, control_w) = cell_widths(ui);
        ui.horizontal(|ui| {
            rows::label_cell(ui, label_w, "Размер окна");
            egui::ComboBox::from_id_salt("window_size_presets")
                .selected_text(size_label(current))
                .width(control_w)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut picked, None, size_label(None));
                    for size in &choices {
                        ui.selectable_value(&mut picked, Some(*size), size_label(Some(*size)));
                    }
                });
        });
        rows::hint(ui, "Ставит ширину и высоту разом.");
        if picked != current {
            self.set_window_size(picked);
        }
    }

    /// Размер окна/кадра из настроек; `None` — «по экрану».
    fn window_size(&self) -> Option<(u32, u32)> {
        (!self.settings.window_by_screen()).then(|| {
            (
                u32::try_from(self.settings.int(WIDTH_KEY)).unwrap_or(1600),
                u32::try_from(self.settings.int(HEIGHT_KEY)).unwrap_or(1200),
            )
        })
    }

    /// Ставит ширину и высоту разом; `None` — «по экрану» (обе стороны `0`).
    fn set_window_size(&mut self, size: Option<(u32, u32)>) {
        let (w, h) = size.map_or(
            (
                options::port_config::BY_SCREEN,
                options::port_config::BY_SCREEN,
            ),
            |(w, h)| (i64::from(w), i64::from(h)),
        );
        self.settings.set(WIDTH_KEY, Value::Int(w));
        self.settings.set(HEIGHT_KEY, Value::Int(h));
    }

    /// Правки общих настроек порта, ещё не сохранённые в `from` (окно до смены установки), переносятся
    /// сюда: смена установки в списке не теряет их и не плодит (общий файл один).
    pub fn adopt_unsaved_port_edits(&mut self, from: &OptionsApp) {
        for key in from.settings.changed_keys(&from.saved) {
            if options::port_config::is_port_key(&key) && catalog::find(&key).is_some() {
                self.settings.set(&key, from.settings.get(&key).clone());
            }
        }
        if from.keymap != from.saved_keymap {
            self.keymap = from.keymap.clone();
        }
        if from.prefs != from.saved_prefs {
            self.prefs = from.prefs.clone();
        }
    }

    /// Строка настройки в таблице; перед шириной окна — строка «Размер окна» со списком готовых размеров.
    fn option_row(&mut self, ui: &mut egui::Ui, table: &mut rows::Table, def: &'static OptionDef) {
        if def.key == WIDTH_KEY {
            table.row(ui, |ui| self.window_size_picker(ui));
        }
        table.row(ui, |ui| self.option_cells(ui, def));
    }

    /// Подпись слева, контрол в колонке постоянной ширины, «↺» за ним, «?» у правого края; под ними подсказка.
    fn option_cells(&mut self, ui: &mut egui::Ui, def: &'static OptionDef) {
        let (label_w, control_w) = cell_widths(ui);
        // «По экрану»: ширина и высота без ползунка (число появится, когда выбран размер из списка).
        let by_screen =
            matches!(def.key, WIDTH_KEY | HEIGHT_KEY) && self.settings.window_by_screen();
        let blocked =
            catalog::inactive_while(def.key).filter(|(other, _)| self.settings.flag(other));
        let editable = matches!(def.status, Status::Applied | Status::NotApplied)
            && !matches!(def.key, "game.movies" | "game.mod")
            && blocked.is_none();
        ui.horizontal(|ui| {
            let label = rows::label_cell(ui, label_w, def.label);
            let toggle = label.clicked() && editable;
            ui.allocate_ui_with_layout(
                egui::vec2(control_w, theme::ROW_HEIGHT),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_min_width(control_w);
                    if by_screen {
                        ui.label("по экрану");
                    } else {
                        ui.add_enabled_ui(editable, |ui| self.control(ui, def, control_w, toggle));
                    }
                },
            );
            // «?» и «↺» — у правого края, в одной колонке во всех строках.
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                match catalog::help_url(def.key) {
                    Some(url) => help_link(ui, &url, def.label),
                    None => {
                        ui.allocate_exact_size(egui::vec2(26.0, 20.0), egui::Sense::hover());
                    }
                }
                if editable
                    && !by_screen
                    && !self.settings.is_default(def.key)
                    && ui
                        .small_button("↺")
                        .on_hover_text("Вернуть значение по умолчанию")
                        .clicked()
                {
                    if matches!(def.key, WIDTH_KEY | HEIGHT_KEY) {
                        // Размер — пара: сброс одной стороны вернул бы «по экрану» и для другой.
                        self.set_window_size(None);
                    } else {
                        self.settings.reset(def.key);
                    }
                }
            });
        });
        if let Some((_, reason)) = blocked {
            ui.label(RichText::new(reason).color(theme::WARN).small());
        }
        rows::hint(ui, def.hint);
        if def.status != Status::Applied {
            let color = if def.status == Status::NotApplied {
                theme::WARN
            } else {
                theme::MUTED
            };
            ui.label(RichText::new(def.status.title()).color(color).small());
        }
        if self.show_all {
            let default = if matches!(def.key, WIDTH_KEY | HEIGHT_KEY) {
                "по экрану (0)".to_owned()
            } else {
                default_text(def)
            };
            ui.label(
                RichText::new(format!("{}  ·  по умолчанию {default}", def.key))
                    .monospace()
                    .weak()
                    .small(),
            );
        }
    }

    /// Контрол настройки шириной `width`; `toggle` — щелчок по подписи (переключает галку).
    fn control(&mut self, ui: &mut egui::Ui, def: &'static OptionDef, width: f32, toggle: bool) {
        match def.kind {
            Kind::Bool => {
                let mut on = self.settings.flag(def.key);
                if toggle {
                    on = !on;
                }
                if ui.checkbox(&mut on, "").changed() || toggle {
                    self.settings.set(def.key, Value::Int(i64::from(on)));
                }
            }
            Kind::Int { min, max } => {
                let mut v = self
                    .settings
                    .int(def.key)
                    .clamp(min, max.min(1_000_000_000));
                ui.spacing_mut().slider_width = slider_width(width);
                if ui
                    .add(egui::Slider::new(&mut v, min..=max.min(1_000_000_000)))
                    .changed()
                {
                    self.settings.set(def.key, Value::Int(v));
                }
            }
            Kind::Float { min, max } => {
                let mut v = self.settings.float(def.key).clamp(min, max);
                ui.spacing_mut().slider_width = slider_width(width);
                if ui
                    .add(
                        egui::Slider::new(&mut v, min..=max)
                            .step_by(0.01)
                            .fixed_decimals(2),
                    )
                    .changed()
                {
                    self.settings.set(def.key, Value::Float(v));
                }
            }
            Kind::Choice(items) => {
                let current = usize::try_from(self.settings.int(def.key))
                    .unwrap_or(0)
                    .min(items.len() - 1);
                let mut picked = current;
                egui::ComboBox::from_id_salt(def.key)
                    .selected_text(items[current])
                    .width(width)
                    .truncate()
                    .show_ui(ui, |ui| {
                        for (index, item) in items.iter().enumerate() {
                            ui.selectable_value(&mut picked, index, *item);
                        }
                    });
                if picked != current {
                    self.settings.set(def.key, Value::Int(picked as i64));
                }
            }
            Kind::Text => {
                let mut text = self.settings.text(def.key).to_owned();
                if ui
                    .add(egui::TextEdit::singleline(&mut text).desired_width(width))
                    .changed()
                {
                    self.settings.set(def.key, Value::Text(text));
                }
            }
        }
    }

    fn group_page(&mut self, ui: &mut egui::Ui, group: catalog::Group) {
        ui.heading(group.title());
        ui.add_space(6.0);
        let mut defs = catalog::group_options(group);
        if !self.show_all {
            defs.retain(|def| def.level == Level::Basic);
        }
        if group == catalog::Group::Yolo {
            self.yolo_page(ui, defs);
            return;
        }
        if defs.is_empty() {
            ui.label("Здесь нет основных опций. Включите «Показать все опции».");
        }
        let mut table = rows::Table::new();
        for def in defs {
            self.option_row(ui, &mut table, def);
        }
        if group == catalog::Group::Input {
            self.keys_section(ui);
        }
    }

    /// Вкладка YOLO: сверху общий выключатель, ниже настройки порта по разделам. Серыми (пока выключатель погашен) бывают разделы «Тактика» и «Затеи YOLO»; перенесённые опции всегда активны.
    fn yolo_page(&mut self, ui: &mut egui::Ui, defs: Vec<&'static OptionDef>) {
        rows::hint(ui, "Всё, что порт добавил к настройкам оригинала.");
        ui.add_space(6.0);
        let on = self.settings.int(YOLO_KEY) != 0;
        let (master, rest): (Vec<_>, Vec<_>) = defs.into_iter().partition(|d| d.key == YOLO_KEY);
        let mut table = rows::Table::new();
        for def in master {
            self.option_row(ui, &mut table, def);
        }
        let last = catalog::YOLO_SECTIONS.len() - 1;
        for (index, section) in catalog::YOLO_SECTIONS.iter().enumerate() {
            let rows: Vec<_> = rest
                .iter()
                .copied()
                .filter(|d| catalog::yolo_section(d.key) == *section)
                .collect();
            if rows.is_empty() && index != last {
                continue;
            }
            let gated = catalog::yolo_section_is_gated(section);
            table.header(ui, section);
            if gated && !on {
                rows::hint(ui, "Работает при включённом «YOLO mode».");
            }
            if rows.is_empty() {
                ui.label(RichText::new("Пока здесь нет отдельных функций.").weak());
            }
            // Серыми бывают разделы, привязанные к yolo::enabled() (`yolo_section_is_gated`).
            ui.add_enabled_ui(on || !gated, |ui| {
                for def in rows {
                    self.option_row(ui, &mut table, def);
                }
            });
        }
    }

    fn mods_page(&mut self, ui: &mut egui::Ui) {
        ui.heading("Модификации");
        ui.add_space(6.0);
        let current_dir = self.settings.text("game.mod").to_owned();
        let selected = self.mods.iter().position(|m| m.dir == current_dir);
        let mod_title = |m: &ModInfo| {
            if m.dir.is_empty() {
                "Без модификации".to_owned()
            } else {
                m.name.clone()
            }
        };
        let selected_text = selected.map_or_else(
            || format!("{current_dir} (не найдена в Mods/)"),
            |index| mod_title(&self.mods[index]),
        );
        let mut picked: Option<String> = None;
        egui::ComboBox::from_id_salt("mods")
            .selected_text(selected_text)
            .width(360.0)
            .show_ui(ui, |ui| {
                for m in &self.mods {
                    if ui
                        .selectable_label(m.dir == current_dir, mod_title(m))
                        .clicked()
                    {
                        picked = Some(m.dir.clone());
                    }
                }
            });
        if let Some(dir) = picked {
            self.settings.set("game.mod", Value::Text(dir));
        }
        ui.add_space(8.0);
        if let Some(index) = selected.filter(|index| !self.mods[*index].dir.is_empty()) {
            let info = &self.mods[index];
            ui.label(format!("Автор: {}", info.author));
            ui.add_space(4.0);
            ui.group(|ui| {
                ui.set_min_width(ui.available_width());
                ui.label(&info.desc);
            });
        } else if self.mods.len() <= 1 {
            ui.label(RichText::new("В каталоге Mods/ рядом с игрой модификаций нет.").weak());
        }
        if self.show_all {
            ui.add_space(8.0);
            ui.label(
                RichText::new("game.mod  ·  каталог модификации в Mods/")
                    .monospace()
                    .weak()
                    .small(),
            );
        }
    }

    /// Папка игры, выбранная в списке установок или добавленная, проверенная и запомненная; забирается один раз.
    pub fn take_new_root(&mut self) -> Option<PathBuf> {
        self.pending_root.take()
    }

    /// Применяет выбор установки (из списка или «Добавить каталог игры…»): негодная — отказ с
    /// причиной в строке сообщений, годная — добавляется в список, становится последней выбранной
    /// и (если это не открытый сейчас каталог) уходит окну-хозяину: настройки пересобираются по её
    /// `kdrport_config/system.cfg`.
    pub(super) fn change_game_dir(&mut self, path: PathBuf) {
        match options::game_dir::validate_game_dir(&path) {
            Err(reason) => {
                self.message = Some((format!("{}: {reason}", folder_name(&path)), true));
            }
            Ok(game) => {
                if let Err(error) = self.remember_install(&path, game) {
                    self.message = Some((format!("Папка принята, но не запомнена: {error}"), true));
                }
                if !options::installs::same_path(&path, &self.root) {
                    self.pending_root = Some(path);
                }
            }
        }
    }

    /// Выпадающий список установок, «Добавить каталог игры…» и «Распаковать игру из установщика…»
    /// (низ окна, над «Запуск игры»). Узкое окно — кнопки второй строкой.
    fn install_picker(&mut self, ui: &mut egui::Ui) {
        let rows = self.install_rows();
        let current = rows
            .iter()
            .find(|(item, _)| options::installs::same_path(&item.path, &self.root))
            .map_or_else(
                || folder_name(&self.root),
                |(item, _)| format!("{} — {}", item.game_label(), folder_name(&item.path)),
            );
        let mut picked: Option<PathBuf> = None;
        let mut add = false;
        let mut unpack = false;
        let unpack_idle = self.unpack_job.is_none();
        let root = self.root.clone();
        let mut combo = |ui: &mut egui::Ui, width: f32| {
            egui::ComboBox::from_id_salt("installs")
                .selected_text(current.clone())
                .width(width)
                .truncate()
                .show_ui(ui, |ui| {
                    for (item, available) in &rows {
                        let open = options::installs::same_path(&item.path, &root);
                        let text = if *available {
                            item.label()
                        } else {
                            format!("{} (недоступна)", item.label())
                        };
                        if ui
                            .add_enabled(*available, egui::Button::selectable(open, text))
                            .clicked()
                            && !open
                        {
                            picked = Some(item.path.clone());
                        }
                    }
                })
                .response
                .on_hover_text("Какую установку открывают настройки и запускает «Запуск игры».");
        };
        let mut buttons = |ui: &mut egui::Ui| {
            use gamepick::unpacking::{UNPACK_HINT, UNPACK_LABEL};
            if ui
                .add_enabled(unpack_idle, egui::Button::new(UNPACK_LABEL))
                .on_hover_text(UNPACK_HINT)
                .clicked()
            {
                unpack = true;
            }
            if ui.button(gamepick::ADD_LABEL).clicked() {
                add = true;
            }
        };
        // Кнопки справа, список забирает оставшуюся ширину; не помещается — кнопки строкой ниже.
        let wide = ui.available_width() >= 760.0;
        let label_width = 54.0;
        let row = egui::vec2(ui.available_width(), 30.0);
        ui.allocate_ui_with_layout(
            row,
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                if wide {
                    buttons(ui);
                }
                let width = ui.available_width() - label_width - ui.spacing().item_spacing.x;
                combo(ui, width.max(160.0));
                ui.label(RichText::new("Игра").strong());
            },
        );
        if !wide {
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    buttons(ui);
                });
            });
        }
        if let Some(path) = picked {
            self.change_game_dir(path);
        }
        if add {
            if let Some(path) = gamepick::pick_folder_dialog() {
                self.change_game_dir(path);
            }
        }
        if unpack {
            if let Some((installer, dest)) = gamepick::unpacking::pick_installer_and_target() {
                self.message = None;
                self.unpack_job = Some(gamepick::unpacking::UnpackJob::start(
                    installer,
                    dest,
                    ui.ctx().clone(),
                ));
            }
        }
    }

    /// Итог распаковки: готовый каталог проходит тот же путь, что «Добавить каталог игры…»
    /// (проверка, список установок, переключение окна); итог или причина — в строке сообщений.
    pub(super) fn finish_unpack(&mut self, outcome: gamepick::unpacking::Outcome) {
        match outcome {
            gamepick::unpacking::Outcome::Done { dest, report } => {
                self.message = Some((report, false));
                self.change_game_dir(dest);
            }
            gamepick::unpacking::Outcome::Failed(reason) => self.message = Some((reason, true)),
        }
    }

    /// Раздел вкладки «Запуск»: сохранённые установки и «Убрать из списка».
    fn installs_section(&mut self, ui: &mut egui::Ui, table: &mut rows::Table) {
        table.header(ui, "Установки игр");
        rows::hint(
            ui,
            "Выбрать и добавить установку — внизу окна. «Убрать из списка» не трогает файлы игры.",
        );
        ui.add_space(4.0);
        let mut forget: Option<PathBuf> = None;
        for (item, available) in self.install_rows() {
            let listed = self.installs.position(&item.path).is_some();
            let open = options::installs::same_path(&item.path, &self.root);
            table.row(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        let mut title = item.game_label();
                        if open {
                            title.push_str("  (открыта)");
                        } else if !available {
                            title.push_str("  (недоступна)");
                        }
                        ui.label(title);
                        ui.label(
                            RichText::new(item.path.display().to_string())
                                .monospace()
                                .weak()
                                .small(),
                        );
                    });
                    if listed {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Убрать из списка").clicked() {
                                forget = Some(item.path.clone());
                            }
                        });
                    }
                });
            });
        }
        if let Some(path) = forget {
            self.forget_install(&path);
        }
    }

    /// Раздел вкладки «Запуск»: открыть папку настроек KDRPort и каталог открытой игры в файловом
    /// менеджере системы (например, чтобы отправить журналы).
    fn folders_section(&mut self, ui: &mut egui::Ui, table: &mut rows::Table) {
        table.header(ui, "Папки");
        let rows: [(&str, &str, bool); 2] = [
            (
                "Открыть папку настроек",
                "Настройки порта (port.cfg, keys.cfg, launcher.cfg) и список установок — общие для всех игр.",
                true,
            ),
            (
                "Открыть папку игры",
                "Открытая установка: kdrport_config (её настройки), kdrport_logs (журналы — при ошибке пришлите эту папку), saves.",
                false,
            ),
        ];
        let mut clicked: Option<bool> = None;
        for (button, hint, user) in rows {
            table.row(ui, |ui| {
                ui.horizontal(|ui| {
                    let (label_w, _) = cell_widths(ui);
                    ui.allocate_ui_with_layout(
                        egui::vec2(label_w, theme::ROW_HEIGHT),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.set_min_width(label_w);
                            if ui.button(button).clicked() {
                                clicked = Some(user);
                            }
                        },
                    );
                    rows::hint(ui, hint);
                });
            });
        }
        if let Some(user) = clicked {
            let result = if user {
                options::game_dir::user_dir()
                    .ok_or_else(|| {
                        "Папка настроек не определена: нет домашней папки пользователя".to_owned()
                    })
                    .and_then(|dir| crate::folders::open_folder(&dir, true))
            } else {
                crate::folders::open_folder(&self.root, false)
            };
            if let Err(error) = result {
                self.message = Some((error, true));
            }
        }
    }

    fn launch_page(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading("О программе");
            ui.add_space(6.0);
            ui.label(RichText::new(options::links::version_line()).weak());
        });
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            link(ui, "Страница проекта на GitHub", options::links::GITHUB_URL);
            ui.add_space(12.0);
            link(
                ui,
                "Выпуски (скачать новую версию)",
                options::links::RELEASES_URL,
            );
            ui.add_space(12.0);
            link(ui, "Справка по настройкам", &wiki_page_url("README.md"));
        });
        ui.add_space(6.0);
        let mut table = rows::Table::new();
        self.installs_section(ui, &mut table);
        self.folders_section(ui, &mut table);
        table.header(ui, "Параметры запуска");
        ui.horizontal(|ui| {
            rows::hint(ui, "Добавки порта к командной строке игры.");
            help_link(ui, &wiki_page_url("launch-flags.md"), "флаги запуска");
        });
        ui.add_space(4.0);
        for flag in LAUNCH_FLAGS {
            if flag.level == Level::Advanced && !self.show_all {
                continue;
            }
            let show_all = self.show_all;
            table.row(ui, |ui| {
                let (label_w, _) = cell_widths(ui);
                let mut on = self.prefs.is_on(flag.id);
                ui.horizontal(|ui| {
                    if rows::label_cell(ui, label_w, flag.label).clicked() {
                        on = !on;
                        self.prefs.set(flag.id, on);
                    }
                    if ui.checkbox(&mut on, "").changed() {
                        self.prefs.set(flag.id, on);
                    }
                });
                rows::hint(ui, flag.hint);
                if show_all {
                    ui.label(RichText::new(flag.arg).monospace().weak().small());
                }
            });
        }
        ui.add_space(8.0);
        rows::hint(
            ui,
            &format!("Файл настроек игры: {}", self.shown(&self.cfg_path)),
        );
    }

    fn handle_screenshot(&mut self, ctx: &egui::Context) {
        let Some(path) = self.plan.screenshot.clone() else {
            return;
        };
        self.frames += 1;
        if self.frames == 4 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
        let shot = ctx.input(|input| {
            input.events.iter().find_map(|event| match event {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(image) = shot {
            let [width, height] = image.size;
            let mut bytes = Vec::with_capacity(width * height * 4);
            for pixel in &image.pixels {
                bytes.extend_from_slice(&pixel.to_array());
            }
            if let Ok(file) = std::fs::File::create(&path) {
                let mut encoder =
                    png::Encoder::new(std::io::BufWriter::new(file), width as u32, height as u32);
                encoder.set_color(png::ColorType::Rgba);
                encoder.set_depth(png::BitDepth::Eight);
                if let Ok(mut writer) = encoder.write_header() {
                    let _ = writer.write_image_data(&bytes);
                }
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else {
            ctx.request_repaint();
        }
    }
}

/// Имя папки установки для подписи (полный путь машины в окне не показываем).
fn folder_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// PNG из ресурсов программы в картинку egui (RGB дополняется непрозрачной альфой); битый файл — `None`.
fn decode_png(bytes: &[u8]) -> Option<egui::ColorImage> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let size = [info.width as usize, info.height as usize];
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgb => buf[..info.buffer_size()]
            .chunks_exact(3)
            .flat_map(|px| [px[0], px[1], px[2], 255])
            .collect(),
        png::ColorType::Rgba => buf[..info.buffer_size()].to_vec(),
        _ => return None,
    };
    Some(egui::ColorImage::from_rgba_unmultiplied(size, &rgba))
}

/// Открыть адрес в браузере системы. Ошибка (нет браузера) — строка в консоль, окно продолжает работать.
pub(crate) fn open_url(url: &str) {
    if let Err(error) = open::that_detached(url) {
        eprintln!("kdrport-options: не открылся браузер для {url}: {error}");
    }
}

/// Адрес страницы справки `docs/wiki/<page>` на GitHub.
pub(crate) fn wiki_page_url(page: &str) -> String {
    format!("{}{page}", options::wiki::WIKI_BASE_URL)
}

/// Ссылка-текст: щелчок открывает адрес в браузере, подсказка показывает сам адрес.
pub(crate) fn link(ui: &mut egui::Ui, text: &str, url: &str) {
    if ui.link(text).on_hover_text(url).clicked() {
        open_url(url);
    }
}

/// Значок «?» рядом с настройкой (как в Orca Slicer): раздел справки по ней в браузере.
pub(crate) fn help_link(ui: &mut egui::Ui, url: &str, what: &str) {
    if ui
        .small_button("?")
        .on_hover_text(format!("Справка: {what}"))
        .clicked()
    {
        open_url(url);
    }
}

/// Ширины колонок строки настройки: подпись и контрол (остаток — «↺» и «?»).
fn cell_widths(ui: &egui::Ui) -> (f32, f32) {
    let available = ui.available_width();
    let label = rows::label_width(available);
    let control = (available - label - 90.0).clamp(140.0, 380.0);
    (label, control)
}

/// Ширина дорожки ползунка в колонке контрола шириной `width` (справа остаётся поле числа).
fn slider_width(width: f32) -> f32 {
    (width - 90.0).clamp(80.0, 280.0)
}

/// Оформление окна — см. [`theme`].
pub fn setup_style(ctx: &egui::Context) {
    theme::apply(ctx);
}

fn default_text(def: &OptionDef) -> String {
    match (def.kind, def.default) {
        (Kind::Bool, catalog::Def::Int(v)) => if v != 0 { "вкл" } else { "выкл" }.to_owned(),
        (Kind::Choice(items), catalog::Def::Int(v)) => {
            items[usize::try_from(v).unwrap_or(0).min(items.len() - 1)].to_owned()
        }
        (_, catalog::Def::Int(v)) => v.to_string(),
        (_, catalog::Def::Float(v)) => format!("{v}"),
        (_, catalog::Def::Text(v)) => format!("«{v}»"),
    }
}

impl eframe::App for OptionsApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        egui::Panel::left("tabs")
            .resizable(false)
            .exact_size(theme::SIDE_WIDTH)
            .show(ui, |ui| self.side_panel(ui));
        egui::Panel::bottom("buttons").show(ui, |ui| self.bottom_bar(ui, &ctx));
        egui::CentralPanel::default().show(ui, |ui| {
            // У редактора сейвов свои прокрутки в двух половинах окна: общая сделала бы их бесконечно высокими.
            if self.tab == Tab::Saves {
                self.saves.show(ui);
                return;
            }
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_max_width(ui.available_width().min(rows::MAX_WIDTH));
                    match self.tab {
                        Tab::Group(group) => self.group_page(ui, group),
                        Tab::Mods => self.mods_page(ui),
                        Tab::Saves => {}
                        Tab::Launch => self.launch_page(ui),
                    }
                });
        });
        self.handle_screenshot(&ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("kdrport-options-ui-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn app(tag: &str, show_all: bool) -> (OptionsApp, PathBuf) {
        let dir = scratch(tag);
        let cfg = dir.join("kdrport_config").join("system.cfg");
        (
            OptionsApp::with_config_path(dir.clone(), cfg, show_all, None, Plan::default()),
            dir,
        )
    }

    /// Вкладка YOLO есть всегда, выключатель по умолчанию погашен.
    #[test]
    fn yolo_tab_exists_and_the_switch_defaults_off() {
        assert!(Tab::all(false).contains(&Tab::Group(catalog::Group::Yolo)));
        let (mut app, dir) = app("yolo", false);
        assert_eq!(app.settings.int(YOLO_KEY), 0);
        assert!(app.settings.is_default(YOLO_KEY));
        app.settings.set(YOLO_KEY, Value::Int(1));
        assert!(!app.settings.is_default(YOLO_KEY));
        let _ = std::fs::remove_dir_all(dir);
    }

    fn make_game(dir: &std::path::Path) {
        std::fs::create_dir_all(dir.join("Data")).unwrap();
        std::fs::create_dir_all(dir.join("Maps")).unwrap();
        std::fs::write(dir.join("Maps").join("h_house.mllev"), b"").unwrap();
    }

    /// Выбор установки: негодная папка отклоняется с причиной и в список не попадает; годная
    /// добавляется последней выбранной, пишется в файл списка и отдаётся окну-хозяину один раз;
    /// выбор уже открытой папки пересборки не просит.
    #[test]
    fn choosing_an_install_validates_remembers_and_hands_over_once() {
        let (mut app, dir) = app("change-dir", false);
        let user = dir.join("user");
        app.use_installs_dir(Some(user.clone()));
        let bad = dir.join("not-a-game");
        std::fs::create_dir_all(&bad).unwrap();
        app.change_game_dir(bad);
        assert!(app.installs.is_empty());
        assert!(app.take_new_root().is_none());
        let (text, is_error) = app.message.clone().unwrap();
        assert!(is_error && text.contains("данных игры"), "{text}");

        let good = dir.join("game");
        make_game(&good);
        app.message = None;
        app.change_game_dir(good.clone());
        assert!(app.message.is_none());
        assert_eq!(app.take_new_root(), Some(good.clone()));
        assert!(app.take_new_root().is_none());
        let saved = options::installs::Installs::load(&user);
        assert_eq!(saved.last().unwrap().path, good);
        assert_eq!(saved.last().unwrap().game, GameKind::KdrRemaster);

        // Открытая сейчас папка: запоминается, но пересобирать нечего.
        make_game(&dir);
        app.change_game_dir(dir.clone());
        assert!(app.take_new_root().is_none());
        assert_eq!(options::installs::Installs::load(&user).items().len(), 2);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Распаковка установщика: готовый каталог добавляется в список и отдаётся окну-хозяину, как
    /// «Добавить каталог игры…»; ошибка — красной строкой, список не трогается.
    #[test]
    fn a_finished_unpack_adds_the_install_like_add_folder() {
        use gamepick::unpacking::Outcome;
        let (mut app, dir) = app("unpack-done", false);
        let user = dir.join("user");
        app.use_installs_dir(Some(user.clone()));
        app.finish_unpack(Outcome::Failed("Не распаковано: битый файл".into()));
        assert!(app.message.clone().unwrap().1);
        assert!(app.installs.is_empty());

        let game = dir.join("unpacked");
        make_game(&game);
        app.finish_unpack(Outcome::Done {
            dest: game.clone(),
            report: "Распаковано: 1 файлов".into(),
        });
        assert_eq!(
            app.message.clone().unwrap(),
            ("Распаковано: 1 файлов".to_owned(), false)
        );
        assert_eq!(app.take_new_root(), Some(game.clone()));
        assert_eq!(
            options::installs::Installs::load(&user)
                .last()
                .unwrap()
                .path,
            game
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Список установок: открытый каталог виден, даже если его нет в списке; недоступная установка
    /// остаётся; «Убрать из списка» трогает только список.
    #[test]
    fn the_install_list_shows_the_open_root_and_forgets_only_the_entry() {
        let (mut app, dir) = app("installs", false);
        let user = dir.join("user");
        let other = dir.join("other");
        make_game(&other);
        let gone = dir.join("unplugged");
        let mut list = Installs::default();
        list.add(&other, GameKind::PowerOfLaw);
        list.select(&gone, GameKind::KdrRemaster);
        list.save(&user).unwrap();
        app.use_installs_dir(Some(user.clone()));
        let rows = app.install_rows();
        assert_eq!(rows.len(), 3, "открытый каталог + две сохранённые");
        assert!(same(&rows[0].0.path, &dir));
        assert!(
            rows[1].1 && !rows[2].1,
            "вторая на месте, третья недоступна"
        );

        // Низ окна и вкладка «Запуск» рисуются со списком.
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let ctx = ui.ctx().clone();
            app.bottom_bar(ui, &ctx);
            app.launch_page(ui);
        });
        output.textures_delta.clear();

        app.forget_install(&gone);
        assert!(other.join("Maps").join("h_house.mllev").is_file());
        let saved = Installs::load(&user);
        assert_eq!(saved.items().len(), 1);
        assert!(saved.last().is_none());
        assert_eq!(app.install_rows().len(), 2);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Несколько установок одной игры (разные версии ремастера в разных папках): каждая добавляется
    /// через «Добавить каталог игры…», узнаётся как ремастер и остаётся в списке отдельной строкой.
    #[test]
    fn several_remaster_installs_are_all_recognised_and_kept() {
        let (mut app, dir) = app("several-remasters", false);
        let user = dir.join("user");
        app.use_installs_dir(Some(user.clone()));
        let versions: Vec<PathBuf> = ["remaster_a", "remaster_b", "remaster_c"]
            .iter()
            .map(|name| dir.join(name))
            .collect();
        for path in &versions {
            make_game(path);
            app.change_game_dir(path.clone());
            assert!(app.message.is_none(), "{:?}", app.message);
        }
        let saved = Installs::load(&user);
        assert_eq!(saved.items().len(), versions.len());
        for (item, path) in saved.items().iter().zip(&versions) {
            assert!(same(&item.path, path));
            assert_eq!(item.game, GameKind::KdrRemaster);
        }
        assert!(same(&saved.last().unwrap().path, &versions[2]));
        let rows = app.install_rows();
        assert_eq!(
            rows.len(),
            versions.len() + 1,
            "открытый каталог + три ремастера"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    /// То же для доремастера и «Власти Закона»: по две папки каждой игры, все узнаются и остаются.
    #[test]
    fn several_preremaster_and_power_of_law_installs_are_all_kept() {
        let (mut app, dir) = app("several-other-games", false);
        let user = dir.join("user");
        app.use_installs_dir(Some(user.clone()));
        let make_preremaster = |root: &std::path::Path| {
            std::fs::create_dir_all(root.join("data")).unwrap();
            std::fs::create_dir_all(root.join("models")).unwrap();
            std::fs::write(root.join("models").join("h_house.bsp"), b"").unwrap();
            std::fs::create_dir_all(root.join("scripts").join("quests")).unwrap();
            std::fs::write(
                root.join("scripts").join("quests").join("quests_1.txt"),
                b"",
            )
            .unwrap();
        };
        let make_power_of_law = |root: &std::path::Path| {
            std::fs::create_dir_all(root.join("Data")).unwrap();
            std::fs::create_dir_all(root.join("Maps")).unwrap();
            std::fs::write(root.join("Maps").join("pd_5floor.mllev"), b"").unwrap();
            std::fs::create_dir_all(root.join("PoLmis")).unwrap();
        };
        let expected = [
            ("pc_a", GameKind::PreRemaster18),
            ("pc_b", GameKind::PreRemaster18),
            ("vz_a", GameKind::PowerOfLaw),
            ("vz_b", GameKind::PowerOfLaw),
        ];
        for (name, game) in expected {
            let path = dir.join(name);
            if game == GameKind::PowerOfLaw {
                make_power_of_law(&path);
            } else {
                make_preremaster(&path);
            }
            app.change_game_dir(path);
            assert!(app.message.is_none(), "{name}: {:?}", app.message);
        }
        let saved = Installs::load(&user);
        assert_eq!(saved.items().len(), expected.len());
        for (item, (name, game)) in saved.items().iter().zip(expected) {
            assert!(same(&item.path, &dir.join(name)));
            assert_eq!(item.game, game, "{name}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    fn same(a: &std::path::Path, b: &std::path::Path) -> bool {
        options::installs::same_path(a, b)
    }

    /// Каждая вкладка рисуется без паники — и с основными опциями, и со всеми.
    #[test]
    fn every_tab_renders_with_and_without_all_options() {
        for show_all in [false, true] {
            let (mut app, dir) = app(&format!("render{show_all}"), show_all);
            let ctx = egui::Context::default();
            for tab in Tab::all(true) {
                let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                    app.show_all = show_all;
                    match tab {
                        Tab::Group(group) => app.group_page(ui, group),
                        Tab::Mods => app.mods_page(ui),
                        Tab::Saves => app.saves.show(ui),
                        Tab::Launch => app.launch_page(ui),
                    }
                });
                output.textures_delta.clear();
            }
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// «Применить» пишет файл игры (все ключи реестра без снятых с поддержки и порт-ключи), чужие ключи не теряются, ОК-цикл читается обратно.
    #[test]
    fn save_writes_the_games_file_and_keeps_foreign_keys() {
        let (mut app, dir) = app("save", false);
        std::fs::create_dir_all(app.cfg_path.parent().unwrap()).unwrap();
        std::fs::write(&app.cfg_path, "future.key \"keep\"\r\ngame.type \"0\"\r\n").unwrap();
        app.settings = Settings::load(&app.cfg_path);
        app.saved = app.settings.clone();
        assert!(!app.dirty());
        app.settings.set("game.type", Value::Int(3));
        assert!(app.dirty());
        assert!(app.save());
        assert!(!app.dirty());
        let text = std::fs::read_to_string(&app.cfg_path).unwrap();
        assert!(text.contains("game.type \"3\"\r\n"));
        assert!(text.contains("future.key \"keep\"\r\n"));
        assert_eq!(
            text.lines().count(),
            56 - options::catalog::RETIRED_KEYS.len() + 38 + 1,
            "реестр без снятых с поддержки, тридцать восемь порт-ключей и один чужой"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Две установки с общей папкой порта: настройки порта одни (окно второй игры видит правку,
    /// сделанную в первой), ключи игры у каждой свои; клавиши и флаги запуска — в общей папке.
    #[test]
    fn port_settings_are_shared_between_installs_and_game_keys_are_not() {
        let base = scratch("shared");
        let user = base.join("user");
        std::fs::create_dir_all(&user).unwrap();
        std::fs::write(options::port_config::path_in(&user), "").unwrap();
        let open = |game: &str| {
            let root = base.join(game);
            let cfg = root.join("kdrport_config").join("system.cfg");
            OptionsApp::with_paths(root, cfg, Some(user.clone()), false, None, Plan::default())
        };
        let mut kdr = open("kdr");
        assert!(kdr.settings.window_by_screen(), "умолчание — по экрану");
        assert_eq!(kdr.keys_path, user.join("keys.cfg"));
        assert_eq!(kdr.launcher_path, user.join("launcher.cfg"));
        kdr.set_window_size(Some((2560, 1440)));
        kdr.settings.set("game.type", Value::Int(0));
        assert!(kdr.save());

        let pc18 = open("pc18");
        assert_eq!(
            pc18.window_size(),
            Some((2560, 1440)),
            "один размер на все игры"
        );
        assert_eq!(pc18.settings.int("game.type"), 2, "ключ игры — свой");
        let kdr_text = std::fs::read_to_string(&kdr.cfg_path).unwrap();
        assert!(!kdr_text.contains("port."), "{kdr_text}");
        let shared = std::fs::read_to_string(options::port_config::path_in(&user)).unwrap();
        assert!(shared.contains("port.window.width \"2560\""), "{shared}");
        assert!(!shared.contains("game."), "{shared}");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Смена установки при несохранённых правках порта: правки едут в окно новой установки (не
    /// теряются), а запись кладёт их один раз в общий файл.
    #[test]
    fn switching_installs_carries_unsaved_port_edits_once() {
        let base = scratch("switch");
        let user = base.join("user");
        std::fs::create_dir_all(&user).unwrap();
        std::fs::write(options::port_config::path_in(&user), "").unwrap();
        let open = |game: &str| {
            let root = base.join(game);
            let cfg = root.join("kdrport_config").join("system.cfg");
            OptionsApp::with_paths(root, cfg, Some(user.clone()), false, None, Plan::default())
        };
        let mut first = open("kdr");
        first.settings.set(YOLO_KEY, Value::Int(1));
        first.settings.set("game.type", Value::Int(0));
        first.assign("run", "KeyU", false);
        let mut second = open("vz");
        second.adopt_unsaved_port_edits(&first);
        assert!(second.settings.flag(YOLO_KEY));
        assert_eq!(
            second.settings.int("game.type"),
            2,
            "ключ игры не переезжает"
        );
        assert_eq!(second.keymap.keys("run"), ["KeyU"]);
        assert!(second.dirty());
        assert!(second.save());
        let shared = std::fs::read_to_string(options::port_config::path_in(&user)).unwrap();
        assert_eq!(shared.matches("port.yolo.enabled").count(), 1);
        assert!(shared.contains("port.yolo.enabled \"1\""));
        assert!(!second.cfg_path.with_file_name("keys.cfg").exists());
        assert!(user.join("keys.cfg").is_file());
        let _ = std::fs::remove_dir_all(&base);
    }

    /// «По экрану» в списке размеров: выбор числа и возврат к умолчанию; страница рисуется в обоих видах.
    #[test]
    fn the_size_list_offers_by_screen_as_the_default() {
        let (mut app, dir) = app("by-screen", true);
        assert_eq!(app.window_size(), None);
        assert!(app.settings.is_default(WIDTH_KEY) && app.settings.is_default(HEIGHT_KEY));
        let ctx = egui::Context::default();
        for size in [None, Some((1920, 1080))] {
            app.set_window_size(size);
            assert_eq!(app.window_size(), size);
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                app.group_page(ui, catalog::Group::Video);
            });
            output.textures_delta.clear();
        }
        assert_eq!(size_label(None), "По экрану (рекомендуется)");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Переназначение клавиши пишется в `keys.cfg` и читается обратно; без изменений файла раскладки не появляется.
    #[test]
    fn rebinding_a_key_is_saved_to_keys_cfg_only_when_changed() {
        let (mut app, dir) = app("keys", false);
        let keys_file = app.keys_path.clone();
        assert!(app.save());
        assert!(!keys_file.exists(), "умолчания не создают файл раскладки");

        app.assign("run", "KeyU", false);
        app.assign("end_turn", "F2", true);
        assert!(app.dirty());
        assert!(app.save());
        assert!(!app.dirty());
        let text = std::fs::read_to_string(&keys_file).unwrap();
        assert_eq!(
            text,
            "port.key.end_turn \"Enter NumpadEnter F2\"\r\nport.key.run \"KeyU\"\r\n"
        );
        let again = Keymap::load(&keys_file);
        assert_eq!(again.keys("run"), ["KeyU"]);

        app.keymap.reset("run");
        app.keymap.reset("end_turn");
        assert!(app.dirty(), "возврат к умолчанию тоже изменение");
        assert!(app.save());
        assert_eq!(std::fs::read_to_string(&keys_file).unwrap(), "");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Страница «Управление» с клавишами рисуется и с захватом, и со спором двух действий.
    #[test]
    fn the_controls_page_renders_with_a_conflict_and_a_pending_capture() {
        let (mut app, dir) = app("keys-render", true);
        app.assign("run", "KeyS", false);
        assert_eq!(app.keymap.conflicts().len(), 1);
        app.capturing = Some(("crouch", false));
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            app.group_page(ui, catalog::Group::Input);
        });
        output.textures_delta.clear();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Каждая подвкладка «Управления» рисуется; открытая подвкладка, которой нет в обычном виде, заменяется первой.
    #[test]
    fn every_keys_subtab_renders() {
        let (mut app, dir) = app("keys-tabs", true);
        let ctx = egui::Context::default();
        for section in keys_page::key_tabs(true) {
            app.keys_tab = section;
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                app.group_page(ui, catalog::Group::Input);
            });
            output.textures_delta.clear();
        }
        app.show_all = false;
        app.keys_tab = options::keymap::Section::Console;
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            app.group_page(ui, catalog::Group::Input);
        });
        assert!(keys_page::key_tabs(false).contains(&app.keys_tab));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Каталог справки в репозитории (`docs/wiki/`).
    fn wiki_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/wiki")
    }

    /// У каждой настройки, которую окно может показать (все вкладки, «Показать все опции»), есть ссылка «?» на раздел справки, и этот раздел есть в `docs/wiki/`.
    #[test]
    fn every_shown_option_has_a_help_link_to_an_existing_section() {
        let mut checked = 0;
        for tab in Tab::all(true) {
            let Tab::Group(group) = tab else { continue };
            for def in catalog::group_options(group) {
                let url = catalog::help_url(def.key)
                    .unwrap_or_else(|| panic!("{}: нет ссылки на справку", def.key));
                let rest = url
                    .strip_prefix(options::wiki::WIKI_BASE_URL)
                    .unwrap_or_else(|| panic!("{url}: не на справку"));
                let (page, anchor) = rest.split_once('#').expect("ссылка с якорем");
                assert_eq!(anchor, options::wiki::help_anchor(def.key));
                let text = std::fs::read_to_string(wiki_dir().join(page))
                    .unwrap_or_else(|e| panic!("{page}: {e}"));
                assert!(
                    text.contains(&format!("\n### {}\n", def.key)),
                    "{page}: нет раздела {}",
                    def.key
                );
                checked += 1;
            }
        }
        assert!(checked > 50, "проверено ключей: {checked}");
    }

    /// Ссылки окна без ключа: раздел клавиш, флаги запуска, оглавление справки — файлы и заголовки на месте; GitHub и выпуски — адреса проекта.
    #[test]
    fn the_fixed_links_point_to_existing_pages() {
        let keys = keys_page::keys_help_url();
        let (page, anchor) = keys
            .strip_prefix(options::wiki::WIKI_BASE_URL)
            .and_then(|rest| rest.split_once('#'))
            .expect("ссылка на раздел клавиш");
        let text = std::fs::read_to_string(wiki_dir().join(page)).unwrap();
        assert!(text.contains("\n## Клавиши\n") && anchor == "клавиши");
        for page in ["launch-flags.md", "README.md"] {
            let url = wiki_page_url(page);
            assert!(url.ends_with(page));
            assert!(wiki_dir().join(page).is_file(), "{page}");
        }
        assert_eq!(
            options::links::GITHUB_URL,
            "https://github.com/petrpopov/kdr"
        );
        assert!(options::links::RELEASES_URL.ends_with("/releases"));
    }

    #[test]
    fn basic_view_hides_advanced_and_legacy_options() {
        let basic: Vec<_> = catalog::group_options(catalog::Group::Video)
            .into_iter()
            .filter(|def| def.level == Level::Basic)
            .map(|def| def.key)
            .collect();
        assert!(basic.contains(&"system.video.gamma"));
        assert!(!basic.contains(&"system.video.reflection"));
        assert!(!Tab::all(false).contains(&Tab::Group(catalog::Group::Legacy)));
        assert!(Tab::all(true).contains(&Tab::Group(catalog::Group::Legacy)));
    }
}
