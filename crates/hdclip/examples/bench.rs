//! Скорость декодирования HD-ролика: `cargo run -p hdclip --release --example bench -- файл.mkv [потоки [задержка]]`
//! Кадры идут подряд (без ожидания частоты); печатается время декодера и перевода в RGBA.
use std::time::Instant;

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("путь к .mkv");
    let threads: u32 = args.next().and_then(|t| t.parse().ok()).unwrap_or(0);
    let delay: u32 = args.next().and_then(|t| t.parse().ok()).unwrap_or(1);
    // Необязательно: увеличить каждый кадр в столько раз (как меню в HD над роликом ×2).
    let up: usize = args.next().and_then(|t| t.parse().ok()).unwrap_or(1);
    let path = std::path::Path::new(&path);
    let info = hdclip::mkv::probe(path).expect("заголовок");
    println!("{info:?}");
    let mut video = hdclip::mkv::VideoReader::open(path).expect("видео");
    let mut dec = hdclip::av1::Decoder::new(threads, delay).expect("декодер");
    let mut rgba = Vec::new();
    let mut frames = 0u32;
    let mut worst = 0f64;
    let mut big = Vec::new();
    let start = Instant::now();
    while let Some(packet) = video.next_packet().expect("пакет") {
        let t = Instant::now();
        if let Some(info) = dec.decode_argb(packet, &mut rgba).expect("кадр") {
            if up > 1 {
                hdclip::resize::upscale_bilinear(
                    &rgba,
                    info.width as usize,
                    info.height as usize,
                    up,
                    &mut big,
                );
            }
            frames += 1;
            worst = worst.max(t.elapsed().as_secs_f64() * 1000.0);
        }
    }
    while dec.drain_argb(&mut rgba).expect("остаток").is_some() {
        frames += 1;
    }
    let secs = start.elapsed().as_secs_f64();
    println!(
        "{frames} кадров за {secs:.2} с = {:.1} кадр/с, в среднем {:.1} мс, худший {worst:.1} мс (потоков {threads}, задержка {delay})",
        f64::from(frames) / secs,
        secs * 1000.0 / f64::from(frames.max(1)),
    );
}
