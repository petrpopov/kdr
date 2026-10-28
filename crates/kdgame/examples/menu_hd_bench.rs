//! Замер кадра главного меню в HD без окна: сборка холста 3200x2400 сценой и уменьшение до окна.
//! HD-слой синтетический (картинки меню настоящей игры, увеличенные «ближайшим» в 4 раза во временный каталог).
//! `cargo run -p kdgame --release --example menu_hd_bench`
use kdgame::core::config::SystemConfig;
use kdgame::shell::scenes::MenuScene;
use kdgame::testkit::{ctx, game_dir, hd_overlay::HdOverlay};
use skin_ui::raster::downscale_area;
use skin_ui::scene::{Scene, UiEvent};
use std::time::Instant;

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

fn main() {
    let game = game_dir();
    let plain = kdgame::data::Assets::with_mod(game.clone(), "");
    let overlay = HdOverlay::new("bench");
    for screen in [
        "MainMenu",
        "GameMenu",
        "CreditsMenu",
        "OptionsMenu",
        "OptionsScreen",
        "VideoMenu",
        "VideoMenuImp",
        "SaveLoad",
    ] {
        overlay.add_screen(&plain, screen);
    }
    println!("HD-картинок положено: {}", overlay.written());
    let assets = std::rc::Rc::new(overlay.assets(&game));
    let mut ctx = ctx();
    for form in ["OptionsMenu", "VideoMenu", "CreditsMenu"] {
        let mut menu = MenuScene::open(assets.clone(), form, SystemConfig::default());
        let mut samples = Vec::new();
        for _ in 0..30 {
            menu.tick(std::time::Duration::from_millis(16), &mut ctx);
            let t = Instant::now();
            let frame = menu.render(&mut ctx);
            let build = ms(t);
            let t = Instant::now();
            std::hint::black_box(downscale_area(&frame, 1440, 1080));
            samples.push(build + ms(t));
        }
        samples.sort_by(f64::total_cmp);
        println!(
            "форма {form}: кадр (сборка + уменьшение) медиана {:.2} мс, худший {:.2} мс",
            samples[15], samples[29]
        );
    }
    let mut menu = MenuScene::open(assets, "MainMenu", SystemConfig::default());
    let t = Instant::now();
    let first = menu.render(&mut ctx);
    println!(
        "первая сборка: {}x{} x{} за {:.2} мс",
        first.w,
        first.h,
        first.scale,
        ms(t)
    );
    if let Some(dir) = std::env::var_os("KDR_BENCH_PNG_DIR") {
        // Кадр так, как он попадёт в окно 1388x993: 4:3 на всю высоту.
        let small = downscale_area(&first, 1324, 993);
        let file =
            std::fs::File::create(std::path::Path::new(&dir).join("menu_main.png")).expect("файл");
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), small.w, small.h);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().expect("заголовок");
        let data: Vec<u8> = small
            .px
            .iter()
            .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8])
            .collect();
        w.write_image_data(&data).expect("данные");
    }
    let buttons = menu.buttons();
    println!("кнопок: {}", buttons.len());
    let (name, rect) = buttons.first().cloned().expect("кнопка");
    let (cx, cy) = ((rect[0] + rect[2]) / 2, (rect[1] + rect[3]) / 2);
    let mut samples = Vec::new();
    for i in 0..40 {
        // Курсор то на кнопке, то мимо: каждый кадр меняет подсветку.
        let (x, y) = if i % 2 == 0 { (cx, cy) } else { (1, 1) };
        menu.on_event(UiEvent::MouseMove { x, y }, &mut ctx);
        let t = Instant::now();
        let frame = menu.render_if_changed(&mut ctx).expect("кадр изменился");
        let build = ms(t);
        let t = Instant::now();
        let small = downscale_area(&frame, 1440, 1080);
        let down = ms(t);
        std::hint::black_box(small);
        samples.push((build, down));
    }
    samples.sort_by(|a, b| (a.0 + a.1).total_cmp(&(b.0 + b.1)));
    let mid = samples[samples.len() / 2];
    let worst = samples[samples.len() - 1];
    println!(
        "кнопка {name}: кадр наведения: сборка {:.2} мс + уменьшение {:.2} мс = {:.2} мс (медиана); худший {:.2} мс",
        mid.0,
        mid.1,
        mid.0 + mid.1,
        worst.0 + worst.1
    );
}
