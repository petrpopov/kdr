//! Инструмент разработчика: декодировать `.bik` в сырые YUV 4:2:0 (плоскости подряд, без
//! запаса) и звук `f32le` чередующийся — для сверки с эталоном.
//!
//!     cargo run -p bink --example bink_dump -- in.bik /tmp/out.yuv [/tmp/out.f32]
use std::io::Write;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let [_, input, yuv_out, rest @ ..] = args.as_slice() else {
        eprintln!("usage: bink_dump <in.bik> <out.yuv> [out.f32]");
        std::process::exit(2);
    };
    let path = std::path::Path::new(input);
    let mut video = bink::Video::open(path).expect("open");
    let h = video.header().clone();
    eprintln!(
        "{}: BIK{} {}x{} {} кадров, {}/{} к/с, звук {:?}",
        input, h.revision as char, h.width, h.height, h.frames, h.fps_num, h.fps_den, h.audio
    );
    let mut out = std::io::BufWriter::new(std::fs::File::create(yuv_out).expect("create"));
    let t = std::time::Instant::now();
    let mut n = 0;
    loop {
        match video.next_frame() {
            Ok(true) => {}
            Ok(false) => break,
            Err(e) => {
                eprintln!("кадр {n}: {e}");
                break;
            }
        }
        let f = video.decoder().yuv();
        for row in f.y.iter().chain(&f.u).chain(&f.v) {
            out.write_all(row).unwrap();
        }
        n += 1;
    }
    eprintln!("видео: {n} кадров за {:?}", t.elapsed());
    if let Some(audio_out) = rest.first() {
        let reader = bink::Reader::open(path).expect("open");
        let Some(mut audio) = bink::Audio::new(reader).expect("audio") else {
            eprintln!("звука нет");
            return;
        };
        let mut out = std::io::BufWriter::new(std::fs::File::create(audio_out).unwrap());
        let t = std::time::Instant::now();
        let mut total = 0usize;
        loop {
            match audio.next_chunk() {
                Ok(Some(chunk)) => {
                    total += chunk.len();
                    for s in chunk {
                        out.write_all(&s.to_le_bytes()).unwrap();
                    }
                }
                Ok(None) => break,
                Err(e) => {
                    eprintln!("звук: {e}");
                    break;
                }
            }
        }
        eprintln!(
            "звук: {} Гц × {}, {total} сэмплов за {:?}",
            audio.sample_rate(),
            audio.channels(),
            t.elapsed()
        );
    }
}
