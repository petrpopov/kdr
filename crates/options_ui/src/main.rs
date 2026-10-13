//! `kdrport-options` — окно настроек порта (замена `Options.exe`).
//!
//! Флаги: `--game-dir <путь>` (по умолчанию поиск как у игры: `KDR_GAME_DIR`, последняя выбранная
//! установка, папка программы), `--all` (сразу
//! «Показать все опции»), `--tab <видео|звук|управление|игра|камера|интерфейс|диагностика|yolo|моды|сейвы|запуск|устаревшее>`,
//! `--section <персонажи|локации|предметы|деньги|json>` (секция вкладки «Сейвы»),
//! `--screenshot <файл.png>` (снять окно и выйти), `--size <ширина>x<высота>` (размер окна, для снимков), `--keys-md` (напечатать `docs/options-keys.md`).
mod app;
mod folders;
mod launcher;
mod saves;
mod theme;

use app::{OptionsApp, Plan, Tab};
use gamepick::Picker;
use options::catalog::Group;
use std::path::PathBuf;

fn parse_tab(name: &str) -> Option<Tab> {
    Some(match name {
        "видео" | "video" => Tab::Group(Group::Video),
        "звук" | "sound" => Tab::Group(Group::Sound),
        "управление" | "input" => Tab::Group(Group::Input),
        "игра" | "gameplay" => Tab::Group(Group::Gameplay),
        "камера" | "camera" => Tab::Group(Group::Camera),
        "интерфейс" | "interface" => Tab::Group(Group::Interface),
        "диагностика" | "diagnostics" => Tab::Group(Group::Diagnostics),
        "yolo" => Tab::Group(Group::Yolo),
        "устаревшее" | "legacy" => Tab::Group(Group::Legacy),
        "моды" | "mods" => Tab::Mods,
        "сейвы" | "saves" => Tab::Saves,
        "запуск" | "launch" => Tab::Launch,
        _ => return None,
    })
}

/// Секция вкладки «Сейвы» по имени из `--section`.
fn parse_section(name: &str) -> Option<saves::sections::Section> {
    use saves::sections::Section;
    Some(match name {
        "персонажи" | "characters" => Section::Characters,
        "локации" | "locations" => Section::Locations,
        "предметы" | "items" => Section::Items,
        "деньги" | "money" => Section::Money,
        "json" | "raw" => Section::Raw,
        _ => return None,
    })
}

/// Иконка окна и Dock (eframe сам ставит её и в Dock на macOS): «синий кристалл» оригинального `Options.exe`
/// (`assets/icons/README.md`). Нечитаемый PNG — окно без иконки, не отказ.
fn window_icon() -> Option<eframe::egui::IconData> {
    let decoder = png::Decoder::new(include_bytes!("../../../assets/icons/kdr-64.png").as_slice());
    let mut reader = decoder.read_info().ok()?;
    let mut rgba = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut rgba).ok()?;
    rgba.truncate(info.buffer_size());
    (info.color_type == png::ColorType::Rgba && info.bit_depth == png::BitDepth::Eight).then_some(
        eframe::egui::IconData {
            rgba,
            width: info.width,
            height: info.height,
        },
    )
}

/// С чего начинает окно.
enum Start {
    Options(PathBuf),
    Pick(Picker),
}

/// Окно-хозяин: либо выбор папки игры (если её не нашли), либо настройки. Выбор другой установки в
/// настройках пересобирает их по её папке.
struct Host {
    state: HostState,
    show_all: bool,
    tab: Option<Tab>,
    /// Снимок окна просят один раз, на первую сборку настроек.
    plan: Option<Plan>,
}

enum HostState {
    Pick(Picker),
    Options(Box<OptionsApp>),
}

impl Host {
    fn new(start: Start, show_all: bool, tab: Option<Tab>, plan: Plan) -> Self {
        let mut host = Self {
            state: HostState::Pick(Picker::new(options::game_dir::Lookup::NotFound)),
            show_all,
            tab,
            plan: Some(plan),
        };
        host.state = match start {
            Start::Options(root) => host.options_for(root),
            Start::Pick(picker) => HostState::Pick(picker),
        };
        host
    }

    fn options_for(&mut self, root: PathBuf) -> HostState {
        let plan = self.plan.take().unwrap_or_default();
        HostState::Options(Box::new(OptionsApp::new(
            root,
            self.show_all,
            self.tab,
            plan,
        )))
    }
}

impl eframe::App for Host {
    fn ui(&mut self, ui: &mut eframe::egui::Ui, frame: &mut eframe::Frame) {
        match &mut self.state {
            HostState::Pick(picker) => {
                let mut action = None;
                eframe::egui::CentralPanel::default().show(ui, |ui| {
                    action = picker.show(ui);
                });
                if let Some(action) = action {
                    picker.apply(action, &mut |path| options::game_dir::remember(path));
                }
                if picker.exit {
                    ui.ctx()
                        .send_viewport_cmd(eframe::egui::ViewportCommand::Close);
                } else if let Some(root) = picker.chosen.clone() {
                    options::migrate_legacy_layout(&root);
                    self.state = self.options_for(root);
                }
            }
            HostState::Options(app) => {
                eframe::App::ui(app.as_mut(), ui, frame);
                if let Some(root) = app.take_new_root() {
                    options::migrate_legacy_layout(&root);
                    let mut next = Box::new(OptionsApp::new(
                        root,
                        self.show_all,
                        self.tab,
                        self.plan.take().unwrap_or_default(),
                    ));
                    // Общие настройки порта одни на все игры: несохранённые правки едут в окно новой установки.
                    next.adopt_unsaved_port_edits(app);
                    self.state = HostState::Options(next);
                }
            }
        }
    }
}

fn main() -> eframe::Result {
    let mut args = std::env::args().skip(1);
    let mut game_dir: Option<PathBuf> = None;
    let mut show_all = false;
    let mut tab: Option<Tab> = None;
    let mut plan = Plan::default();
    let mut size = [980.0_f32, 700.0];
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--keys-md" => {
                print!("{}", options::catalog::render_markdown());
                return Ok(());
            }
            "--game-dir" => game_dir = args.next().map(PathBuf::from),
            "--all" => show_all = true,
            "--tab" => tab = args.next().as_deref().and_then(parse_tab),
            "--section" => {
                plan.saves_section = args.next().as_deref().and_then(parse_section);
            }
            "--screenshot" => plan.screenshot = args.next().map(PathBuf::from),
            "--size" => {
                if let Some((w, h)) = args.next().as_deref().and_then(|s| s.split_once('x')) {
                    if let (Ok(w), Ok(h)) = (w.parse(), h.parse()) {
                        size = [w, h];
                    }
                }
            }
            _ => {}
        }
    }
    // Корень: `--game-dir` берётся как задан; иначе общий поиск, как у игры (`KDR_GAME_DIR`, последняя
    // выбранная установка, папка программы, текущая папка — каждый кандидат проверяется); не нашли —
    // окно выбора папки со списком установок прямо в этом окне.
    let start = match game_dir {
        Some(root) => Start::Options(root),
        None => match options::game_dir::lookup() {
            options::game_dir::Lookup::Found(root) => Start::Options(root),
            lookup => Start::Pick(Picker::with_installs(
                lookup,
                &options::game_dir::installs(),
            )),
        },
    };
    if let Start::Options(root) = &start {
        options::migrate_legacy_layout(root);
    }
    let mut viewport = eframe::egui::ViewportBuilder::default().with_title("KDRPort — настройки");
    if let Some(icon) = window_icon() {
        viewport = viewport.with_icon(icon);
    }
    let native = eframe::NativeOptions {
        viewport: viewport
            .with_inner_size(size)
            .with_min_inner_size([760.0, 500.0]),
        ..Default::default()
    };
    eframe::run_native(
        "kdrport-options",
        native,
        Box::new(move |cc| {
            app::setup_style(&cc.egui_ctx);
            Ok(Box::new(Host::new(start, show_all, tab, plan)))
        }),
    )
}
