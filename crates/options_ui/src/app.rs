//! Окно `Options`: вкладки по смыслу, кнопки ОК/Применить/Отмена/Запуск игры.
//!
//! Набор опций и их границы — из каталога (`options::catalog`), UI ничего не придумывает: что
//! попало в окно, определяет каталог (служебные ключи не показываются; с ключом
//! запуска `--all` у опций видны имя ключа и умолчание).
use crate::launcher::{self, LaunchPrefs};
use crate::theme;
use eframe::egui::{self, Color32, RichText};
use options::catalog::{self, Kind, Level, OptionDef, Status, Value, LAUNCH_FLAGS};
use options::installs::{Install, Installs};
use options::{GameKind, Keymap, ModInfo, Settings};
use std::path::{Path, PathBuf};

mod hd_page;
mod keys_page;
mod rows;
mod search;
use search::{Search, Target};
pub(crate) mod saves_page;

/// Вкладка окна.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Group(catalog::Group),
    Mods,
    /// HD-ресурсы: скачивание и удаление HD-пака открытой установки.
    Hd,
    Saves,
    Launch,
}

impl Tab {
    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            Tab::Group(group) => group.title(),
            Tab::Mods => "Модификации",
            Tab::Hd => "HD-ресурсы",
            Tab::Saves => "Сейвы",
            Tab::Launch => "Запуск",
        }
    }

    /// Вкладки в порядке показа (служебные ключи `Legacy` своей вкладки не имеют).
    #[must_use]
    pub fn all() -> Vec<Tab> {
        let mut tabs: Vec<Tab> = catalog::Group::TABS
            .iter()
            .map(|g| Tab::Group(*g))
            .collect();
        tabs.push(Tab::Mods);
        tabs.push(Tab::Hd);
        tabs.push(Tab::Saves);
        tabs.push(Tab::Launch);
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
const YOLO_KEY: &str = catalog::YOLO_ENABLED_KEY;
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
    /// Файл профиля установки (`port.*`, `options::port_config`), если перенос сделан; `None` —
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
    search: Search,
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
    /// До ответа в диалоге не трогаем ни установки, ни их настройки.
    switch_request: Option<PathBuf>,
    /// Игра в открытом каталоге (подпись, если его нет в списке).
    root_game: GameKind,
    /// Версия игры открытой установки ([`options::game_version::detect_version`]).
    root_version: Option<String>,
    /// Сохранённые установки (`options::installs`) и доступна ли папка (проверяется при открытии окна).
    installs: Installs,
    available: Vec<bool>,
    /// Папка пользователя, где лежит список; `None` — список только в памяти (тесты).
    installs_dir: Option<PathBuf>,
    dialogs: gamepick::Dialogs,
    /// Идущая распаковка установщика («Распаковать игру из установщика…»).
    unpack_job: Option<gamepick::unpacking::UnpackJob>,
    /// Вкладка «HD-ресурсы»: пак открытой установки и фоновая загрузка.
    hd: hd_page::HdPage,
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
        let user_dir = options::game_dir::user_dir();
        let profile = user_dir
            .as_deref()
            .map(|dir| options::port_config::prepare_in(dir, &root))
            .transpose();
        let (port_dir, error) = match profile {
            Ok(dir) => (dir, None),
            Err(error) => (
                None,
                Some((
                    format!(
                        "Не удалось открыть профиль: {error}. Используются настройки самой игры."
                    ),
                    true,
                )),
            ),
        };
        let mut app = Self::with_paths(root, cfg_path, port_dir, show_all, tab, plan);
        app.message = error;
        app.root_game = options::detect_game(&app.root);
        app.root_version = options::game_version::detect_version(&app.root, app.root_game);
        app.hd.set_game(app.root_game);
        app.use_installs_dir(user_dir);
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

    /// То же с явным путём `system.cfg` и без отдельного файла порта (тесты не трогают настоящий файл игры).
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

    /// Явные пути: `system.cfg` игры и папка профиля установки (`port.cfg`, `keys.cfg`,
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
        let profile_dir = port_dir.unwrap_or_else(|| cfg_path.with_file_name(""));
        let launcher_path = profile_dir.join(options::port_config::LAUNCHER_FILE);
        let settings = Settings::load_split(&cfg_path, port_path.as_deref());
        let keys_path = profile_dir.join(options::keymap::FILE_NAME);
        let keymap = Keymap::load(&keys_path);
        let prefs = LaunchPrefs::load(&launcher_path);
        let mods = options::scan_mods(&root.to_string_lossy());
        let mut saves = saves_page::SavesPage::new(root.clone());
        let hd = hd_page::HdPage::new(root.clone());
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
            search: Search::default(),
            tab: tab.unwrap_or(Tab::Group(catalog::Group::Video)),
            show_all,
            message: None,
            pending_root: None,
            switch_request: None,
            root_game: GameKind::Unknown,
            root_version: None,
            installs: Installs::default(),
            available: Vec::new(),
            installs_dir: None,
            dialogs: gamepick::Dialogs::default(),
            unpack_job: None,
            hd,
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
                    .map(|path| format!(" и {} (профиль установки)", folder_name(path)))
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

    /// Картинки игр слева: КДР (левая колонна главного меню оригинала 2002 года с его же табличкой
    /// названия, `res.pak: pictures/interface/MainMenu/Interface.tga` версии 1.08) и «Власть Закона» (из
    /// стартового окна `StartUp.exe` ВЗ: `Launcher/images`) — обе вшиты в программу, из каталога игры
    /// ничего не читается.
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
        let tabs = Tab::all();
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
                    let button = ui.selectable_label(
                        self.tab == tab,
                        RichText::new(tab.title()).size(theme::SIZE_TAB),
                    );
                    if self.tab == tab && self.search.reveal_tab {
                        button.scroll_to_me(None);
                        self.search.reveal_tab = false;
                    }
                    if button.clicked() {
                        self.tab = tab;
                        self.search = Search::default();
                        self.capturing = None;
                    }
                }
            });
    }

    fn bottom_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, frame: &eframe::Frame) {
        if let Some(outcome) = self.unpack_job.as_mut().and_then(|job| job.poll(ctx)) {
            self.unpack_job = None;
            self.finish_unpack(outcome);
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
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
                ui.add_enabled_ui(self.unpack_job.is_none() && !self.dialogs.busy(), |ui| {
                    self.install_picker(ui, frame);
                });
                if let Some(job) = &self.unpack_job {
                    ui.add_space(4.0);
                    job.show(ui);
                }
            });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if self.unpack_job.is_some() || self.dialogs.busy() {
                ui.disable();
            }
            let compact = ui.available_width() < 520.0;
            let launch = egui::Button::new(
                RichText::new(if compact {
                    "Запуск"
                } else {
                    "Запуск игры"
                })
                .size(theme::SIZE_TAB)
                .strong()
                .color(Color32::WHITE),
            )
            .fill(theme::ACCENT)
            .min_size(egui::vec2(if compact { 104.0 } else { 180.0 }, 34.0));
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
                let size = egui::vec2(if compact { 66.0 } else { 96.0 }, 30.0);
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
                .truncate()
                .width(control_w)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut picked, None, size_label(None));
                    for size in &choices {
                        ui.selectable_value(&mut picked, Some(*size), size_label(Some(*size)));
                    }
                });
        });
        rows::hint(ui, "Установка ширины и высоты экрана");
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

    /// Строка настройки в таблице; перед шириной окна — строка «Размер окна» со списком готовых размеров.
    fn option_row(&mut self, ui: &mut egui::Ui, table: &mut rows::Table, def: &'static OptionDef) {
        if def.key == WIDTH_KEY {
            let row = table.row(ui, |ui| self.window_size_picker(ui));
            self.search.mark(ui, Target::WindowSize, &row);
        }
        let row = table.row(ui, |ui| self.option_cells(ui, def));
        self.search.mark(ui, Target::Option(def.key), &row);
    }

    /// Подпись слева, контрол в колонке постоянной ширины, «↺» за ним, «?» у правого края; под ними подсказка.
    fn option_cells(&mut self, ui: &mut egui::Ui, def: &'static OptionDef) {
        let (label_w, control_w) = cell_widths(ui);
        // «По экрану»: ширина и высота без ползунка (число появится, когда выбран размер из списка).
        let by_screen =
            matches!(def.key, WIDTH_KEY | HEIGHT_KEY) && self.settings.window_by_screen();
        // HD-картинки без HD-файлов включать нечем: опция недоступна, подсказка ведёт на вкладку.
        let hd_missing = def.key == hd_page::HD_ART_KEY && !self.hd.has_layer();
        let blocked = catalog::active_only_with(def.key)
            .filter(|(owner, _)| !self.settings.flag(owner))
            .or_else(|| {
                catalog::inactive_while(def.key).filter(|(other, _)| self.settings.flag(other))
            })
            .or_else(|| hd_missing.then_some((def.key, hd_page::HD_MISSING_HINT)));
        let editable = matches!(def.status, Status::Applied | Status::NotApplied)
            && !matches!(def.key, "game.movies" | "game.mod")
            && blocked.is_none();
        ui.horizontal(|ui| {
            let label = if options::wiki::is_port_marked(def) {
                rows::label_cell_marked(ui, label_w, def.label)
            } else {
                rows::label_cell(ui, label_w, def.label)
            };
            let toggle = label.clicked() && editable;
            ui.allocate_ui_with_layout(
                egui::vec2(control_w, theme::ROW_HEIGHT),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_min_width(control_w);
                    if by_screen {
                        ui.label("по экрану");
                    } else if hd_missing {
                        ui.add_enabled(false, egui::Checkbox::new(&mut false, ""));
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

    /// Вкладка настроек по разделам каталога. На YOLO всё, кроме выключателя, серое, пока он погашен; на
    /// обычных вкладках опции порта помечены значком (подпись о нём — под заголовком).
    fn group_page(&mut self, ui: &mut egui::Ui, group: catalog::Group) {
        let mut defs = catalog::group_options(group);
        if !self.show_all {
            defs.retain(|def| def.level == Level::Basic);
        }
        if group == catalog::Group::Yolo {
            rows::hint(
                ui,
                "Опции порта, которые меняют механику и игровой процесс. Работают только при включённом «YOLO mode».",
            );
        } else if defs.iter().any(|def| options::wiki::is_port_marked(def)) {
            rows::hint(
                ui,
                &format!(
                    "{} — добавлено портом, в оригинальной игре этой настройки нет.",
                    options::wiki::PORT_MARK
                ),
            );
        }
        ui.add_space(6.0);
        let gated_off = group == catalog::Group::Yolo && self.settings.int(YOLO_KEY) == 0;
        let mut table = rows::Table::new();
        for name in catalog::sections(group) {
            let rows: Vec<_> = defs
                .iter()
                .copied()
                .filter(|def| catalog::section(def.key) == *name)
                .collect();
            if rows.is_empty() {
                continue;
            }
            if !name.is_empty() {
                table.header(ui, name);
            }
            for def in rows {
                let enabled = !gated_off || def.key == YOLO_KEY;
                ui.add_enabled_ui(enabled, |ui| self.option_row(ui, &mut table, def));
            }
        }
        if group == catalog::Group::Input {
            self.keys_section(ui);
        }
    }

    fn mods_page(&mut self, ui: &mut egui::Ui) {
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
        let combo = egui::ComboBox::from_id_salt("mods")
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
        self.search.mark(ui, Target::Mod, &combo.response);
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
        if self.unpack_job.is_some() {
            return;
        }
        if self.dirty() && !options::installs::same_path(&path, &self.root) {
            self.switch_request = Some(path);
            return;
        }
        self.select_install(path);
    }

    fn select_install(&mut self, path: PathBuf) {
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

    fn confirm_switch(&mut self, ctx: &egui::Context) {
        let Some(path) = self.switch_request.take() else {
            return;
        };
        let reply = egui::Modal::new(egui::Id::new("switch_install")).show(ctx, |ui| {
            ui.set_max_width(415.0);
            ui.heading("Сохранить изменения?");
            ui.label(format!(
                "Настройки «{}» не сохранены. Перейти к «{}»?",
                folder_name(&self.root),
                folder_name(&path)
            ));
            ui.horizontal_wrapped(|ui| {
                if ui.button("Сохранить и перейти").clicked() {
                    Some(true)
                } else if ui.button("Не сохранять").clicked() {
                    Some(false)
                } else if ui.button("Отмена").clicked() {
                    ui.close();
                    None
                } else {
                    None
                }
            })
            .inner
        });
        match reply.inner {
            Some(save) => {
                if !save || self.save() {
                    self.select_install(path);
                }
            }
            None if !reply.should_close() => self.switch_request = Some(path),
            None => {}
        }
    }

    /// Выпадающий список установок, «Добавить каталог игры…» и «Распаковать игру из установщика…»
    /// (низ окна, над «Запуск игры»). Узкое окно — кнопки второй строкой.
    fn install_picker(&mut self, ui: &mut egui::Ui, frame: &eframe::Frame) {
        let rows = self.install_rows();
        let current = rows
            .iter()
            .find(|(item, _)| options::installs::same_path(&item.path, &self.root))
            .map_or_else(
                || folder_name(&self.root),
                |(item, _)| format!("{} — {}", item.game_label(), folder_name(&item.path)),
            );
        let mut picked: Option<PathBuf> = None;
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
        let compact = ui.available_width() < 515.0;
        let mut buttons = |ui: &mut egui::Ui| {
            use gamepick::unpacking::{UNPACK_HINT, UNPACK_LABEL};
            if ui
                .button(if compact {
                    "Распаковать…"
                } else {
                    UNPACK_LABEL
                })
                .on_hover_text(UNPACK_HINT)
                .clicked()
            {
                self.dialogs.pick_installer(frame);
            }
            if ui
                .button(if compact {
                    "Добавить игру…"
                } else {
                    gamepick::ADD_LABEL
                })
                .on_hover_text(gamepick::ADD_LABEL)
                .clicked()
            {
                self.dialogs.pick_game(frame);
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
                // У ComboBox width — минимум: ограничиваем и область раскладки.
                // Иначе длинное имя папки сдвигает влево всю нижнюю панель.
                ui.allocate_ui_with_layout(
                    egui::vec2(width, 30.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| combo(ui, width),
                );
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
        match self.dialogs.poll(ui.ctx()) {
            Some(gamepick::Selection::Game(path)) => self.change_game_dir(path),
            Some(gamepick::Selection::Unpack { installer, dest }) => {
                self.message = None;
                self.unpack_job = Some(gamepick::unpacking::UnpackJob::start(
                    installer,
                    dest,
                    ui.ctx().clone(),
                ));
            }
            None => {}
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
                "Профиль этой установки: port.cfg, keys.cfg и launcher.cfg. У каждой папки игры свой набор настроек.",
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
                self.port_path
                    .as_ref()
                    .and_then(|p| p.parent())
                    .or_else(|| self.cfg_path.parent())
                    .ok_or_else(|| {
                        "Папка настроек не определена: нет домашней папки пользователя".to_owned()
                    })
                    .and_then(|dir| crate::folders::open_folder(dir, true))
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
            rows::hint(
                ui,
                &format!(
                    "Флаги командной строки игры. {} — добавлено портом: у оригинала флагов запуска нет.",
                    options::wiki::PORT_MARK
                ),
            );
            help_link(ui, &wiki_page_url("launch-flags.md"), "флаги запуска");
        });
        ui.add_space(4.0);
        for flag in LAUNCH_FLAGS {
            if flag.level == Level::Advanced && !self.show_all {
                continue;
            }
            let show_all = self.show_all;
            let row = table.row(ui, |ui| {
                let (label_w, _) = cell_widths(ui);
                let mut on = self.prefs.is_on(flag.id);
                ui.horizontal(|ui| {
                    // У оригинала флаги командной строки мертвы (`sub_43D2D0`): все флаги — порта.
                    if rows::label_cell_marked(ui, label_w, flag.label).clicked() {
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
            self.search.mark(ui, Target::Flag(flag.id), &row);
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
    // Отдельные резервы под число, сброс и справку: на узком экране
    // переносим подпись, а не вытесняем значение из видимой части строки.
    let label = rows::label_width(available).min((available - 270.0).max(108.0));
    let control = (available - label - 96.0).clamp(100.0, CONTROL_MAX);
    (label, control)
}

/// Наибольшая ширина колонки контрола: дальше строка тянется пустым местом до «↺» и «?» у правого края.
const CONTROL_MAX: f32 = 560.0;

/// Ширина дорожки ползунка в колонке контрола шириной `width` (справа остаётся поле числа).
fn slider_width(width: f32) -> f32 {
    (width - 112.0).max(38.0)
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
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll_hd();
        egui::Panel::left("tabs")
            .resizable(false)
            .exact_size(if ui.available_width() < 730.0 {
                155.0
            } else {
                theme::SIDE_WIDTH
            })
            .show(ui, |ui| self.side_panel(ui));
        egui::Panel::bottom("buttons").show(ui, |ui| self.bottom_bar(ui, &ctx, frame));
        egui::CentralPanel::default().show(ui, |ui| {
            self.search_bar(ui);
            // У редактора сейвов свои прокрутки в двух половинах окна: общая сделала бы их бесконечно высокими.
            if self.tab == Tab::Saves {
                self.saves.show(ui);
                return;
            }
            egui::ScrollArea::vertical()
                .id_salt(self.tab.title())
                .auto_shrink([false, false])
                .show(ui, |ui| match self.tab {
                    Tab::Group(group) => self.group_page(ui, group),
                    Tab::Mods => self.mods_page(ui),
                    Tab::Hd => self.hd_page(ui),
                    Tab::Saves => {}
                    Tab::Launch => self.launch_page(ui),
                });
        });
        self.confirm_switch(&ctx);
        self.handle_screenshot(&ctx);
    }
}

#[cfg(test)]
mod tests;
