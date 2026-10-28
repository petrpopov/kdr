//! Замер стоимости кадра HD-холста (3200x2400) без окна: заливка, блит картинки на весь холст,
//! уменьшение до размера окна. `cargo run -p skin_ui --release --example hd_raster_bench`.
use skin_ui::raster::{downscale_area, Canvas};
use std::time::Instant;

fn time<T>(name: &str, mut f: impl FnMut() -> T) {
    let mut best = f64::MAX;
    for _ in 0..8 {
        let t = Instant::now();
        std::hint::black_box(f());
        best = best.min(t.elapsed().as_secs_f64() * 1000.0);
    }
    println!("{name:<44} {best:7.2} мс");
}

fn main() {
    let mut bg = Canvas::with_scale(800, 600, 4);
    for (i, p) in bg.px.iter_mut().enumerate() {
        *p = 0xFF00_0000 | (i as u32).wrapping_mul(2654435761) >> 8;
    }
    let mut canvas = Canvas::with_scale(800, 600, 4);
    time("fill 3200x2400", || canvas.fill(0xFF00_0000));
    time("blit_alpha 3200x2400 (непрозрачный)", || {
        canvas.blit_alpha(&bg, 0, 0)
    });
    time("blit_opaque 3200x2400", || canvas.blit_opaque(&bg, 0, 0));
    time("clone 3200x2400", || canvas.clone());
    time("downscale_area -> 1440x1080", || {
        downscale_area(&canvas, 1440, 1080)
    });
    time("downscale_area -> 1388x993", || {
        downscale_area(&canvas, 1388, 993)
    });
    let one = Canvas::new(800, 600);
    time("blit 1x -> 4x nearest 800x600", || {
        canvas.blit_alpha(&one, 0, 0)
    });
}
