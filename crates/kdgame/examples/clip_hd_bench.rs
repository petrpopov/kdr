//! Кадр главного меню с HD-петлёй на весь экран, без окна: холст 3200x2400 + кадр ролика + уменьшение до окна.
//! HD-слой синтетический: картинки меню (как в `menu_hd_bench`) и ролик `.mkv`, собранный из настоящего `.bik`
//! (`ffmpeg ... -vf scale=iw*4:ih*4:flags=lanczos -c:v libsvtav1 -c:a flac`).
//!
//! `KDR_GAME_DIR=<ВЗ> cargo run -p kdgame --release --example clip_hd_bench -- <ролик.mkv> [логическое имя .bik]`
//! (по умолчанию `polmis/binks/tr.bik`, форма `MainMenu`). Кадры идут с настоящим темпом (тик 16 мс).
use kdgame::core::config::SystemConfig;
use kdgame::shell::scenes::MenuScene;
use kdgame::testkit::{ctx, hd_overlay::HdOverlay};
use skin_ui::raster::downscale_area;
use skin_ui::scene::Scene;
use std::time::{Duration, Instant};

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

fn stats(label: &str, mut v: Vec<f64>) {
    if v.is_empty() {
        println!("{label}: нет кадров");
        return;
    }
    v.sort_by(f64::total_cmp);
    println!(
        "{label}: {} кадров, медиана {:.2} мс, 95% {:.2} мс, худший {:.2} мс",
        v.len(),
        v[v.len() / 2],
        v[v.len() * 95 / 100],
        v[v.len() - 1]
    );
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mkv = std::path::PathBuf::from(args.next().expect("путь к .mkv"));
    let logical = args
        .next()
        .unwrap_or_else(|| "polmis/binks/tr.bik".to_owned());
    let game = std::path::PathBuf::from(std::env::var_os("KDR_GAME_DIR").expect("KDR_GAME_DIR"));
    let plain = kdgame::data::Assets::with_mod(game.clone(), "");
    let overlay = HdOverlay::new("clip-bench");
    overlay.add_screen(&plain, "MainMenu");
    println!("HD-картинок положено: {}", overlay.written());
    let with_video = std::env::var_os("KDR_BENCH_NO_VIDEO").is_none();
    if with_video {
        overlay.add_video(&logical, &mkv, &plain.asset(&logical));
    }
    let assets = std::rc::Rc::new(overlay.assets(&game));
    let _hd = kdgame::data::hd::force_hd_art(true);
    let mut ctx = ctx();
    let t = Instant::now();
    let mut menu = MenuScene::open(assets, "MainMenu", SystemConfig::default());
    println!("открытие формы: {:.1} мс", ms(t));
    let (mut with_frame, mut without_frame) = (Vec::new(), Vec::new());
    let (mut ticks, mut builds, mut downs, mut dirty_ticks) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let started = Instant::now();
    for _ in 0..240 {
        let t = Instant::now();
        menu.tick(Duration::from_millis(16), &mut ctx);
        let tick = ms(t);
        let t = Instant::now();
        let frame = menu.render_if_changed(&mut ctx);
        let total = match frame {
            Some(frame) => {
                let build = ms(t);
                let t = Instant::now();
                std::hint::black_box(downscale_area(&frame, 1440, 1080));
                let down = ms(t);
                let all = tick + build + down;
                builds.push(build);
                downs.push(down);
                dirty_ticks.push(tick);
                with_frame.push(all);
                all
            }
            None => {
                without_frame.push(tick);
                tick
            }
        };
        ticks.push(tick);
        // Остальное время кадра окно отдаёт событиям и ожиданию.
        let spent = Duration::from_secs_f64(total / 1000.0);
        std::thread::sleep(Duration::from_millis(16).saturating_sub(spent));
    }
    println!("всего {:.1} с", started.elapsed().as_secs_f64());
    stats("тик формы (все)", ticks);
    stats(
        "тик формы (кадры с перерисовкой: перевод кадра ролика)",
        dirty_ticks,
    );
    stats("сборка холста", builds);
    stats("уменьшение до окна 1440x1080", downs);
    stats(
        "кадр с перерисовкой (тик + сборка + уменьшение)",
        with_frame,
    );
    stats("кадр без перерисовки (тик)", without_frame);
}
