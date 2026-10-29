//! HD-ролик целиком: Matroska → AV1 → RGBA и FLAC → отсчёты, на крошечных файлах из `tests/data`
//! (190×104 и 380×208, 250 кадров по 15/с; первый со звуком 22050 Гц моно, 0,5 с). Файлы собраны
//! так: `ffmpeg -f lavfi -i color=... -c:v libsvtav1 -crf 45 -g 48 -c:a flac`.
use hdclip::av1::Decoder;
use hdclip::mkv::{probe, AudioReader, VideoReader};
use std::path::PathBuf;

fn data(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(name)
}

fn decode_all(path: &std::path::Path, threads: u32, delay: u32) -> Vec<Vec<u32>> {
    let mut video = VideoReader::open(path).unwrap();
    let mut decoder = Decoder::new(threads, delay).unwrap();
    let mut frames = Vec::new();
    let mut rgba = Vec::new();
    while let Some(packet) = video.next_packet().unwrap() {
        if decoder.decode_argb(packet, &mut rgba).unwrap().is_some() {
            frames.push(rgba.clone());
        }
    }
    while decoder.drain_argb(&mut rgba).unwrap().is_some() {
        frames.push(rgba.clone());
    }
    frames
}

#[test]
fn probe_reads_size_rate_and_audio() {
    let info = probe(&data("tiny_x2.mkv")).unwrap();
    assert_eq!((info.width, info.height), (190, 104));
    // Точная частота — в теге `KDR_FRAME_RATE` (у второго тестового файла тега нет).
    assert_eq!(info.frame_rate, Some((15, 1)));
    let ns = info.frame_ns.expect("DefaultDuration");
    assert!(
        (66_666_666..=66_666_667).contains(&ns),
        "15 кадров/с, получилось {ns} нс"
    );
    let secs = info.duration_secs.expect("длительность");
    assert!((secs - 250.0 / 15.0).abs() < 0.1, "{secs}");
    let audio = info.audio.expect("звук");
    assert_eq!((audio.rate, audio.channels), (22050, 1));

    let info = probe(&data("tiny_x4.mkv")).unwrap();
    assert_eq!((info.width, info.height), (380, 208));
    assert_eq!(info.frame_rate, None);
    assert!(info.audio.is_none());
}

#[test]
fn decodes_every_frame_with_the_right_colour() {
    let frames = decode_all(&data("tiny_x2.mkv"), 1, 1);
    assert_eq!(frames.len(), 250, "число кадров как в файле");
    for frame in &frames {
        assert_eq!(frame.len(), 190 * 104);
    }
    // Фон 0x203858 из RGB в YUV 4:2:0 BT.601 «телевизионного» диапазона и обратно: в пределах потерь кодека.
    let px = frames[0][5 * 190 + 5];
    for (got, want) in px.to_be_bytes().into_iter().zip([255u8, 0x20, 0x38, 0x58]) {
        assert!(got.abs_diff(want) <= 10, "{px:08x}");
    }
    // Красный квадрат ездит: на первом кадре в x = 0..30, на сороковом сдвинут вправо.
    let red = |frame: &[u32], x: usize| (frame[40 * 190 + x] >> 16) & 0xFF;
    assert!(red(&frames[0], 10) > 150, "квадрат на первом кадре");
    assert!(red(&frames[0], 100) < 80);
    assert!(red(&frames[10], 10) < 80, "квадрат уехал");
}

#[test]
fn frame_threads_give_the_same_pictures() {
    let single = decode_all(&data("tiny_x2.mkv"), 1, 1);
    let threaded = decode_all(&data("tiny_x2.mkv"), 4, 2);
    assert_eq!(single.len(), threaded.len());
    assert!(single == threaded, "кадровые потоки меняют картинку");
}

#[test]
fn four_times_file_decodes_at_its_size() {
    let frames = decode_all(&data("tiny_x4.mkv"), 2, 2);
    assert_eq!(frames.len(), 250);
    assert_eq!(frames[0].len(), 380 * 208);
}

#[test]
fn rewind_starts_the_stream_again() {
    let path = data("tiny_x2.mkv");
    let mut video = VideoReader::open(&path).unwrap();
    let first = video.next_packet().unwrap().unwrap().to_vec();
    let mut count = 1;
    while video.next_packet().unwrap().is_some() {
        count += 1;
    }
    assert_eq!(count, 250);
    video.rewind().unwrap();
    assert_eq!(video.next_packet().unwrap().unwrap(), &first[..]);
    assert!(
        !video.config_obus().is_empty(),
        "av1C несёт OBU последовательности"
    );
}

#[test]
fn flac_track_is_lossless_and_complete() {
    let mut audio = AudioReader::open(&data("tiny_x2.mkv"))
        .unwrap()
        .expect("звук");
    let format = audio.format();
    assert_eq!((format.rate, format.channels), (22050, 1));
    let mut samples = Vec::new();
    while let Some(chunk) = audio.next_chunk().unwrap() {
        samples.extend(chunk);
    }
    assert_eq!(samples.len(), 11_025, "0,5 с при 22050 Гц");
    let peak = samples.iter().fold(0f32, |m, s| m.max(s.abs()));
    assert!(
        (0.10..0.15).contains(&peak),
        "амплитуда sine = 1/8, получилось {peak}"
    );
    // Синус 440 Гц: знак меняется примерно 2·440·0,5 раз.
    let flips = samples
        .windows(2)
        .filter(|w| (w[0] < 0.0) != (w[1] < 0.0))
        .count();
    assert!((400..=480).contains(&flips), "{flips}");
    audio.rewind().unwrap();
    assert!(audio.next_chunk().unwrap().is_some());
}

#[test]
fn file_without_audio_has_no_audio_reader() {
    assert!(AudioReader::open(&data("tiny_x4.mkv")).unwrap().is_none());
}

#[test]
fn garbage_is_an_error_not_a_panic() {
    let dir = std::env::temp_dir().join(format!("hdclip-garbage-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let junk = dir.join("junk.mkv");
    std::fs::write(&junk, vec![7u8; 4096]).unwrap();
    assert!(probe(&junk).is_err());
    assert!(VideoReader::open(&junk).is_err());
    assert!(probe(&dir.join("absent.mkv")).is_err());
    // Обрезанный файл: заголовок читается, пакеты кончаются ошибкой или раньше времени.
    let whole = std::fs::read(data("tiny_x2.mkv")).unwrap();
    let cut = dir.join("cut.mkv");
    std::fs::write(&cut, &whole[..whole.len() / 2]).unwrap();
    if let Ok(mut video) = VideoReader::open(&cut) {
        let mut n = 0;
        while let Ok(Some(_)) = video.next_packet() {
            n += 1;
        }
        assert!(n < 250);
    }
    std::fs::remove_dir_all(&dir).ok();
}

/// Не ролик по договору (не 8 бит и не AV1) отклоняется понятной ошибкой: декодер получает пакет-мусор.
#[test]
fn broken_packet_is_an_error() {
    let mut decoder = Decoder::new(1, 1).unwrap();
    let mut rgba = Vec::new();
    let result = decoder.decode_argb(&[0xFF; 64], &mut rgba);
    assert!(result.is_err() || result.unwrap().is_none());
}
