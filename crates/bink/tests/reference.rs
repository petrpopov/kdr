//! Проверки декодера на роликах самих игр. Без данных тесты пропускаются (печатают почему).
//!
//! Каталоги игр: `KDR_BINK_DIRS` (через `:`), иначе `KDR_GAME_DIR` и все известные установки на
//! T7. Сверка с эталоном требует `ffmpeg` в PATH — он нужен ТОЛЬКО здесь, у разработчика, в
//! поставку порта не входит: эталон декодируется в память и сравнивается покадрово.
//!
//! - [`every_game_film_decodes`] — каждый `.bik` всех игр: все кадры видео и весь звук без
//!   ошибок, число кадров = заголовку, длительность звука = длительности видео.
//! - [`matches_reference_decoder`] — короткие ролики каждого вида: кадры YUV совпадают с
//!   эталоном (средняя ошибка кадра ≤ 0.05 уровня, на деле 0), звук — по числу сэмплов и
//!   с расхождением < 1e-4. `KDR_BINK_FULL=1` сверяет ВСЕ ролики (несколько минут).
//! - [`decodes_faster_than_real_time`] — тяжелейший ролик 800×600 декодируется быстрее показа.

use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const KNOWN: &[&str] = &[
    "/Volumes/T7/Games/ParadiseCracked_1.8.0",
    "/Volumes/T7/Games/ParadiseCrackedRemaster",
    "/Volumes/T7/Games/ParadiseCrackedRemaster_2.05",
    "/Volumes/T7/Games/ParadiseCrackedRemaster_2.1",
    "/Volumes/T7/Games/PowerOfLawMissions",
];

fn game_dirs() -> Vec<PathBuf> {
    let list: Vec<PathBuf> = match std::env::var("KDR_BINK_DIRS") {
        Ok(s) => s.split(':').map(PathBuf::from).collect(),
        Err(_) => std::env::var_os("KDR_GAME_DIR")
            .map(PathBuf::from)
            .into_iter()
            .chain(KNOWN.iter().map(PathBuf::from))
            .collect(),
    };
    list.into_iter().filter(|d| d.is_dir()).collect()
}

/// Все `.bik` каталога игры (обход дерева, регистр расширения любой), без повторов между
/// установками (одинаковое имя + размер = один и тот же файл).
fn all_films() -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        let mut entries: Vec<_> = rd.flatten().map(|e| e.path()).collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                if depth < 3 {
                    walk(&p, out, depth + 1);
                }
            } else if p
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("bik"))
                // `._имя` — служебные файлы macOS на внешнем диске, не ролики.
                && !p
                    .file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with("._"))
            {
                out.push(p);
            }
        }
    }
    let mut files = Vec::new();
    for d in game_dirs() {
        walk(&d, &mut files, 0);
    }
    let mut seen = HashSet::new();
    files.retain(|p| {
        let key = (
            p.file_name().map(|n| n.to_ascii_lowercase()),
            std::fs::metadata(p).map(|m| m.len()).unwrap_or(0),
        );
        seen.insert(key)
    });
    files
}

fn decode_audio(path: &Path) -> Option<(u32, u16, Vec<f32>)> {
    let mut audio = bink::Audio::new(bink::Reader::open(path).ok()?).expect("звук открылся")?;
    let mut all = Vec::new();
    while let Some(chunk) = audio
        .next_chunk()
        .unwrap_or_else(|e| panic!("{}: звук: {e}", path.display()))
    {
        all.extend(chunk);
    }
    Some((audio.sample_rate(), audio.channels(), all))
}

#[test]
fn every_game_film_decodes() {
    let films = all_films();
    if films.is_empty() {
        eprintln!("skip: нет каталогов игр с .bik");
        return;
    }
    for path in &films {
        let mut video =
            bink::Video::open(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let h = video.header().clone();
        assert_eq!(h.revision, b'i', "{}", path.display());
        let mut n = 0u32;
        while video
            .next_frame()
            .unwrap_or_else(|e| panic!("{}: кадр {n}: {e}", path.display()))
        {
            n += 1;
        }
        assert_eq!(n, h.frames, "{}: число кадров", path.display());
        if let Some((rate, channels, samples)) = decode_audio(path) {
            let audio_secs = samples.len() as f64 / channels as f64 / rate as f64;
            let video_secs = h.frames as f64 * h.frame_seconds();
            // Звук пакуется блоками до ~0.1 с и может идти чуть впереди картинки.
            assert!(
                (audio_secs - video_secs).abs() < 0.6,
                "{}: звук {audio_secs:.2} с, видео {video_secs:.2} с",
                path.display()
            );
            assert!(samples.iter().all(|s| s.is_finite() && s.abs() <= 4.0));
        }
        eprintln!("ok {} ({} кадров)", path.display(), n);
    }
    eprintln!("проверено {} роликов", films.len());
}

fn have_ffmpeg() -> bool {
    Command::new("ffmpeg")
        .arg("-version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Сверить один ролик с эталоном; паника с описанием при расхождении.
fn compare_with_reference(path: &Path) {
    let mut video = bink::Video::open(path).unwrap();
    let h = video.header().clone();
    let (w, hh) = (h.width as usize, h.height as usize);
    let (cw, ch) = (w.div_ceil(2), hh.div_ceil(2));
    let frame_size = w * hh + 2 * cw * ch;
    let mut child = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(path)
        .args([
            "-fps_mode",
            "passthrough",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "yuv420p",
            "-",
        ])
        .stdout(Stdio::piped())
        .spawn()
        .expect("ffmpeg");
    let mut stdout = child.stdout.take().unwrap();
    let mut reference = vec![0u8; frame_size];
    let mut mine = Vec::with_capacity(frame_size);
    let mut frames = 0u32;
    let mut worst = 0f64;
    loop {
        let got_ref = stdout.read_exact(&mut reference).is_ok();
        let got_mine = video.next_frame().unwrap();
        assert_eq!(
            got_ref,
            got_mine,
            "{}: число кадров расходится на {frames}",
            path.display()
        );
        if !got_ref {
            break;
        }
        let f = video.decoder().yuv();
        mine.clear();
        for row in f.y.iter().chain(&f.u).chain(&f.v) {
            mine.extend_from_slice(row);
        }
        let err: u64 = mine
            .iter()
            .zip(&reference)
            .map(|(&a, &b)| (a as i32 - b as i32).unsigned_abs() as u64)
            .sum();
        let mean = err as f64 / frame_size as f64;
        worst = worst.max(mean);
        assert!(
            mean <= 0.05,
            "{}: кадр {frames}: средняя ошибка {mean:.4}",
            path.display()
        );
        frames += 1;
    }
    let _ = child.wait();
    assert_eq!(frames, h.frames);

    if let Some((_, _, samples)) = decode_audio(path) {
        let out = Command::new("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(path)
            .args(["-vn", "-f", "f32le", "-"])
            .output()
            .expect("ffmpeg");
        let reference: Vec<f32> = out
            .stdout
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect();
        assert_eq!(
            samples.len(),
            reference.len(),
            "{}: число сэмплов",
            path.display()
        );
        let max = samples
            .iter()
            .zip(&reference)
            .map(|(a, b)| (a - b).abs())
            .fold(0f32, f32::max);
        assert!(max < 1e-4, "{}: звук расходится на {max}", path.display());
    }
    eprintln!(
        "ok {}: {frames} кадров, худшая средняя ошибка {worst:.4}",
        path.display()
    );
}

#[test]
fn matches_reference_decoder() {
    if !have_ffmpeg() {
        eprintln!("skip: нет ffmpeg для эталона");
        return;
    }
    let films = all_films();
    if films.is_empty() {
        eprintln!("skip: нет каталогов игр с .bik");
        return;
    }
    let full = std::env::var_os("KDR_BINK_FULL").is_some();
    // Без полного режима — короткие ролики (до 12 МБ): все петли меню, заставки, оба вида
    // звука (`tr.bik` — моно DCT, `buka.bik` — ДПФ 22 кГц, `intro.bik` ремастера — DCT стерео).
    let picked: Vec<&PathBuf> = films
        .iter()
        .filter(|p| full || std::fs::metadata(p).map(|m| m.len()).unwrap_or(0) < 12_500_000)
        .collect();
    for p in picked {
        compare_with_reference(p);
    }
}

#[test]
fn decodes_faster_than_real_time() {
    let films = all_films();
    // Самый тяжёлый вид: 800×600 со звуком.
    let Some(path) = films.iter().find(|p| {
        bink::Reader::open(p).is_ok_and(|r| r.header().width == 800 && !r.header().audio.is_empty())
    }) else {
        eprintln!("skip: нет ролика 800×600");
        return;
    };
    let mut video = bink::Video::open(path).unwrap();
    let period = video.header().frame_seconds();
    let mut rgba = Vec::new();
    let frames = 120.min(video.header().frames) as usize;
    let t = Instant::now();
    for _ in 0..frames {
        assert!(video.next_frame().unwrap());
        video.write_rgba(&mut rgba);
    }
    let video_time = t.elapsed();
    let t = Instant::now();
    let _ = decode_audio(path);
    let audio_time = t.elapsed();
    let total_secs = video.header().frames as f64 * period;
    let per_frame = video_time / frames as u32;
    eprintln!(
        "{}: кадр с переводом в RGBA {per_frame:?} при периоде {:.1} мс; весь звук ({total_secs:.1} с) за {audio_time:?}",
        path.display(),
        period * 1000.0
    );
    assert!(
        per_frame < Duration::from_secs_f64(period),
        "видео медленнее реального времени"
    );
    assert!(
        audio_time < Duration::from_secs_f64(total_secs / 4.0),
        "звук медленнее реального времени"
    );
}
