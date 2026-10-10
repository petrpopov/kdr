//! `kdr-options` — окно настроек порта (замена `Options.exe`).
//!
//! Флаги: `--game-dir <путь>` (по умолчанию `KDR_GAME_DIR`, затем поиск как у игры), `--all` (сразу
//! «Показать все опции»), `--tab <видео|звук|управление|игра|камера|интерфейс|диагностика|yolo|моды|сейвы|запуск|устаревшее>`,
//! `--section <персонажи|локации|предметы|деньги|json>` (секция вкладки «Сейвы»),
//! `--screenshot <файл.png>` (снять окно и выйти), `--keys-md` (напечатать `docs/options-keys.md`).
mod app;
mod launcher;
mod saves;
mod theme;

use app::{OptionsApp, Plan, Tab};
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

fn main() -> eframe::Result {
    let mut args = std::env::args().skip(1);
    let mut game_dir: Option<PathBuf> = None;
    let mut show_all = false;
    let mut tab: Option<Tab> = None;
    let mut plan = Plan::default();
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
            _ => {}
        }
    }
    let root = game_dir
        .or_else(options::discover_game_root)
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
    let mut viewport =
        eframe::egui::ViewportBuilder::default().with_title("Код Доступа: Рай — настройки порта");
    if let Some(icon) = window_icon() {
        viewport = viewport.with_icon(icon);
    }
    let native = eframe::NativeOptions {
        viewport: viewport
            .with_inner_size([980.0, 700.0])
            .with_min_inner_size([760.0, 500.0]),
        ..Default::default()
    };
    eframe::run_native(
        "kdr-options",
        native,
        Box::new(move |cc| {
            app::setup_style(&cc.egui_ctx);
            Ok(Box::new(OptionsApp::new(root, show_all, tab, plan)))
        }),
    )
}
