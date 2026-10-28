//! Сравнение фильтров увеличения шрифтового атласа: PNG в каталоге `$1` (по умолчанию `/tmp/font_hd`).
//! Для каждой гарнитуры — лист «4x» (строка текста на каждый фильтр) и лист «окно» (то же, уменьшенное до масштаба окна 1388x993, как оно реально попадёт на экран).
//! `cargo run -p kdgame --example dump_font_hd -- /tmp/font_hd`
use kdgame::data::vfs::Assets;
use kdgame::model::font::Font;
use kdgame::model::font_hd::{upscale, HdAtlas, HdFilter, Kernel};
use skin_ui::raster::{downscale_area, Canvas};

const SAMPLE: &str = "Новая игра - Load Game 0123456789 Wg";
const COLOR: u32 = 0xFFE8_D8A0;
const BACK: u32 = 0xFF18_1410;

fn filters() -> Vec<(&'static str, Option<HdFilter>)> {
    let f = |kernel, curve| Some(HdFilter { kernel, curve });
    vec![
        ("1x nearest (как оригинал)", None),
        ("nearest x4", f(Kernel::Nearest, None)),
        ("bilinear", f(Kernel::Bilinear, None)),
        ("catmull-rom", f(Kernel::CatmullRom, None)),
        ("lanczos3", f(Kernel::Lanczos3, None)),
        (
            "catmull-rom + curve .18-.82",
            f(Kernel::CatmullRom, Some((0.18, 0.82))),
        ),
        (
            "catmull-rom + curve .25-.75",
            f(Kernel::CatmullRom, Some((0.25, 0.75))),
        ),
        (
            "catmull-rom + curve .10-.90",
            f(Kernel::CatmullRom, Some((0.10, 0.90))),
        ),
        (
            "lanczos3 + curve .18-.82",
            f(Kernel::Lanczos3, Some((0.18, 0.82))),
        ),
    ]
}

fn draw_line(canvas: &mut Canvas, font: &Font, atlas: Option<&HdAtlas>, x: i32, y: i32) {
    let s = atlas.map_or(1, |a| a.scale) as i32;
    for placed in font.layout_line(SAMPLE, x, y) {
        let g = placed.glyph;
        for row in 0..g.height * s {
            for col in 0..g.width * s {
                let cov = match atlas {
                    Some(a) => {
                        let (sx, sy) = (g.x * s + col, g.y * s + row);
                        a.coverage[(sy as u32 * a.width + sx as u32) as usize]
                    }
                    None => {
                        let (sx, sy) = (g.x + col, g.y + row);
                        font.atlas[(sy as u32 * font.atlas_width + sx as u32) as usize]
                    }
                };
                if cov == 0 {
                    continue;
                }
                canvas.over_physical(
                    placed.screen_x * s + col,
                    placed.screen_y * s + row,
                    (u32::from(cov) << 24) | (COLOR & 0xFF_FFFF),
                );
            }
        }
    }
}

fn save(path: &std::path::Path, canvas: &Canvas) {
    let file = std::fs::File::create(path).expect("файл");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), canvas.w, canvas.h);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().expect("заголовок");
    let mut data = Vec::with_capacity(canvas.px.len() * 3);
    for &p in &canvas.px {
        data.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, p as u8]);
    }
    w.write_image_data(&data).expect("данные");
}

fn main() {
    let out = std::path::PathBuf::from(
        std::env::args()
            .nth(1)
            .unwrap_or_else(|| "/tmp/font_hd".into()),
    );
    std::fs::create_dir_all(&out).expect("каталог");
    let assets = Assets::with_mod(kdgame::testkit::game_dir(), "");
    for face in ["smallest", "msg_s", "mila_s", "msg_b", "biggest"] {
        let Some(font) = kdgame::model::font_mgr::load_face(&assets, face) else {
            eprintln!("{face}: нет шрифта");
            continue;
        };
        let lh = font.line_height as i32 + 6;
        let width = font.measure(SAMPLE) + 12;
        let list = filters();
        // Лист 4x: физические 4x пикселей, строки подряд.
        let mut sheet = Canvas::with_scale(width as u32, (lh * list.len() as i32) as u32, 4);
        sheet.fill(BACK);
        let mut variants = Vec::new();
        for (i, (_, filter)) in list.iter().enumerate() {
            let atlas = filter.map(|f| upscale(&font, 4, f));
            if let Some(a) = &atlas {
                draw_line(&mut sheet, &font, Some(a), 6, i as i32 * lh + 3);
            } else {
                // Оригинал, увеличенный «ближайшим»: рисуем в 1x и растягиваем.
                let mut small = Canvas::new(width as u32, lh as u32);
                small.fill(BACK);
                draw_line(&mut small, &font, None, 6, 3);
                let mut big = Canvas::with_scale(width as u32, lh as u32, 4);
                big.blit_opaque(&small, 0, 0);
                for y in 0..big.h {
                    for x in 0..big.w {
                        sheet.px[((i as u32 * lh as u32 * 4 + y) * sheet.w + x) as usize] =
                            big.get(x, y);
                    }
                }
            }
            variants.push(atlas);
        }
        save(&out.join(format!("{face}_4x.png")), &sheet);
        // Лист «окно»: 4x -> 1.735x (окно 1388 / 800) усреднением по площади, как показывает вывод HD-холста.
        let (ww, wh) = (
            (sheet.w as f32 * 1.735 / 4.0) as u32,
            (sheet.h as f32 * 1.735 / 4.0) as u32,
        );
        let mut window = downscale_area(&sheet, ww, wh);
        // Первая строка — оригинал 1x, увеличенный билинейно до окна (так выглядело бы меню оригинала на окне).
        let mut small = Canvas::new(width as u32, lh as u32);
        small.fill(BACK);
        draw_line(&mut small, &font, None, 6, 3);
        let row_h = (lh as f32 * 1.735) as u32;
        for y in 0..row_h {
            for x in 0..ww {
                let fx = x as f32 / 1.735 - 0.5;
                let fy = y as f32 / 1.735 - 0.5;
                let (x0, y0) = (fx.floor().max(0.0) as u32, fy.floor().max(0.0) as u32);
                let (x1, y1) = ((x0 + 1).min(small.w - 1), (y0 + 1).min(small.h - 1));
                let (tx, ty) = (
                    (fx - x0 as f32).clamp(0.0, 1.0),
                    (fy - y0 as f32).clamp(0.0, 1.0),
                );
                let mix = |c: u32, shift: u32| {
                    let g = |px: u32| ((small.get(px.min(small.w - 1), 0) >> shift) & 0xFF) as f32;
                    let _ = g;
                    let a = ((small.get(x0, y0) >> shift) & 0xFF) as f32;
                    let b = ((small.get(x1, y0) >> shift) & 0xFF) as f32;
                    let cc = ((small.get(x0, y1) >> shift) & 0xFF) as f32;
                    let d = ((small.get(x1, y1) >> shift) & 0xFF) as f32;
                    let _ = c;
                    let top = a + (b - a) * tx;
                    let bottom = cc + (d - cc) * tx;
                    (top + (bottom - top) * ty) as u32
                };
                window.px[(y * window.w + x) as usize] =
                    0xFF00_0000 | mix(0, 16) << 16 | mix(0, 8) << 8 | mix(0, 0);
            }
        }
        save(&out.join(format!("{face}_window.png")), &window);
        println!("{face}: line {} -> {}", font.line_height, out.display());
    }
}
