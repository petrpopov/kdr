//! HD-ролики без данных игры: настоящий `.bik` заменён заголовком Bink нужного размера (кадры в нём пустые — до декодирования Bink дело не доходит), HD-файл — крошечный `tiny_x2.mkv`/`tiny_x4.mkv` из `hdclip/tests/data` (190×104 и 380×208, 250 кадров по 15/с, у первого звук).
use super::ClipSource;
use crate::data::vfs::Assets;
use skin_ui::scene::{FramePixels, FrameSource};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Временный каталог теста: игра с `binks-kdr/<имя>.bik` и слой `kdrport_hd/common`.
pub(crate) struct Rig {
    pub(crate) root: PathBuf,
}

/// Заголовок Bink 1 (`BIKi`) без звука и с пустыми кадрами.
pub(crate) fn fake_bik(
    width: u32,
    height: u32,
    fps_num: u32,
    fps_den: u32,
    frames: u32,
) -> Vec<u8> {
    let head = 44 + (frames as usize + 1) * 4;
    let mut out = Vec::with_capacity(head);
    out.extend_from_slice(b"BIKi");
    out.extend_from_slice(&(head as u32 - 8).to_le_bytes());
    out.extend_from_slice(&frames.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&frames.to_le_bytes());
    for value in [width, height, fps_num, fps_den, 0, 0] {
        out.extend_from_slice(&value.to_le_bytes());
    }
    for _ in 0..=frames {
        out.extend_from_slice(&(head as u32).to_le_bytes());
    }
    out
}

fn hdclip_file(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../hdclip/tests/data")
        .join(name)
}

impl Rig {
    pub(crate) fn new(tag: &str) -> Self {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let serial = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("kdr-hdclip-{tag}-{}-{serial}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for dir in [
            "game/binks-kdr",
            "kdrport_update",
            "kdrport_hd/common/binks-kdr",
        ] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        Self { root }
    }

    /// Кладёт `.bik` (`bik` — его содержимое) и HD-файл `hd` (имя в `hdclip/tests/data`); в опись идёт сумма `.bik` или `crc`, если задана.
    pub(crate) fn put(&self, bik: &[u8], hd: &str, crc: Option<u32>) {
        std::fs::write(self.root.join("game/binks-kdr/fake.bik"), bik).unwrap();
        std::fs::copy(
            hdclip_file(hd),
            self.root.join("kdrport_hd/common/binks-kdr/fake.mkv"),
        )
        .unwrap();
        std::fs::write(
            self.root.join("kdrport_hd/common").join("hd_manifest.txt"),
            format!(
                "{:08x}\tbinks-kdr/fake.bik\n",
                crc.unwrap_or_else(|| crc32fast::hash(bik))
            ),
        )
        .unwrap();
    }

    pub(crate) fn assets(&self) -> Assets {
        Assets::with_update_dirs(
            self.root.join("game"),
            "",
            &[self.root.join("kdrport_update")],
        )
    }

    pub(crate) fn open(&self) -> Option<ClipSource> {
        let _hd = crate::data::hd::force_hd_art(true);
        ClipSource::open_clip(&self.assets(), "binks-kdr/fake.bik")
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// Кадры подряд, пока источник не кончится или не набралось `limit`.
fn pull(clip: &mut ClipSource, limit: usize) -> usize {
    let period = clip.frame_period();
    let mut got = 0;
    let mut waited = 0;
    // Подряд не больше 5 с без кадра: декодер на загруженной машине бывает медленным, но не стоит.
    while got < limit && !clip.finished() && waited < 2500 {
        if clip.next_rgba(period).is_some() {
            got += 1;
            waited = 0;
        } else {
            // Декодер не успел: пауза, время кадра не теряется.
            waited += 1;
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    got
}

#[test]
fn matching_hd_file_replaces_the_original() {
    let rig = Rig::new("match");
    rig.put(&fake_bik(95, 52, 15, 1, 250), "tiny_x2.mkv", None);
    let mut clip = rig.open().expect("открылся");
    assert!(clip.is_hd());
    assert_eq!(clip.scale(), 2);
    assert_eq!(clip.frame_period(), Duration::from_secs_f64(1.0 / 15.0));
    let (buf, w, h) = clip.next_rgba(Duration::ZERO).expect("первый кадр сразу");
    assert_eq!((w, h), (190, 104));
    assert_eq!(buf.len(), 190 * 104 * 4);
    // Всего кадров ровно столько же, сколько в `.bik`, и ролик кончается.
    assert_eq!(1 + pull(&mut clip, 1000), 250);
    assert!(clip.finished());
}

#[test]
fn four_times_file_is_accepted_too() {
    let rig = Rig::new("x4");
    rig.put(&fake_bik(95, 52, 15, 1, 250), "tiny_x4.mkv", None);
    let mut clip = rig.open().expect("открылся");
    assert!(clip.is_hd());
    let (_, w, h, scale) = clip.next_pixels(Duration::ZERO).expect("кадр");
    assert_eq!((w, h, scale), (380, 208, 4));
}

#[test]
fn looping_hd_clip_never_finishes() {
    let rig = Rig::new("loop");
    rig.put(&fake_bik(95, 52, 15, 1, 250), "tiny_x2.mkv", None);
    let mut clip = rig.open().expect("открылся").looping(true);
    // Больше кадров, чем в файле: петля обязана начать сначала.
    assert_eq!(pull(&mut clip, 600), 600);
    assert!(!clip.finished());
}

#[test]
fn option_off_plays_the_original() {
    let rig = Rig::new("off");
    rig.put(&fake_bik(95, 52, 15, 1, 250), "tiny_x2.mkv", None);
    let _off = crate::data::hd::force_hd_art(false);
    let clip = ClipSource::open_clip(&rig.assets(), "binks-kdr/fake.bik").expect("оригинал");
    assert!(!clip.is_hd());
    assert_eq!(clip.scale(), 1);
}

#[test]
fn foreign_original_plays_the_original() {
    let rig = Rig::new("crc");
    rig.put(
        &fake_bik(95, 52, 15, 1, 250),
        "tiny_x2.mkv",
        Some(0xDEAD_BEEF),
    );
    assert!(!rig.open().expect("оригинал").is_hd());
}

#[test]
fn missing_manifest_line_plays_the_original() {
    let rig = Rig::new("nomanifest");
    rig.put(&fake_bik(95, 52, 15, 1, 250), "tiny_x2.mkv", None);
    std::fs::remove_file(rig.root.join("kdrport_hd/common/hd_manifest.txt")).unwrap();
    assert!(!rig.open().expect("оригинал").is_hd());
}

#[test]
fn wrong_size_plays_the_original() {
    // Оригинал 96×52: HD-файл 190×104 не вдвое больше.
    let rig = Rig::new("size");
    rig.put(&fake_bik(96, 52, 15, 1, 250), "tiny_x2.mkv", None);
    assert!(!rig.open().expect("оригинал").is_hd());
    // 3 раза не годится: оригинал 63×34.67… — берём 190/2: 95 → множитель 2, но оригинал 190×104 даёт множитель 1.
    let rig = Rig::new("size1");
    rig.put(&fake_bik(190, 104, 15, 1, 250), "tiny_x2.mkv", None);
    assert!(!rig.open().expect("оригинал").is_hd(), "множитель 1 не HD");
}

#[test]
fn wrong_rate_plays_the_original() {
    let rig = Rig::new("rate");
    rig.put(&fake_bik(95, 52, 25, 1, 250), "tiny_x2.mkv", None);
    assert!(!rig.open().expect("оригинал").is_hd());
}

#[test]
fn wrong_frame_count_plays_the_original() {
    let rig = Rig::new("count");
    rig.put(&fake_bik(95, 52, 15, 1, 100), "tiny_x2.mkv", None);
    assert!(!rig.open().expect("оригинал").is_hd());
}

#[test]
fn broken_hd_file_plays_the_original() {
    let rig = Rig::new("broken");
    let bik = fake_bik(95, 52, 15, 1, 250);
    rig.put(&bik, "tiny_x2.mkv", None);
    std::fs::write(
        rig.root.join("kdrport_hd/common/binks-kdr/fake.mkv"),
        vec![1u8; 2048],
    )
    .unwrap();
    assert!(!rig.open().expect("оригинал").is_hd());
}

#[test]
fn output_scale_resamples_hd_frames() {
    let rig = Rig::new("target");
    rig.put(&fake_bik(95, 52, 15, 1, 250), "tiny_x2.mkv", None);
    let mut clip = rig.open().expect("открылся");
    // Холст в 4 раза плотнее оригинала: первый кадр приводится сразу.
    clip.set_output_scale(4);
    let (buf, w, h, scale) = clip.next_pixels(Duration::ZERO).expect("кадр");
    assert_eq!((w, h, scale), (380, 208, 4));
    assert!(matches!(buf, FramePixels::Argb(px) if px.len() == 380 * 208));
    // Кадры, ушедшие в очередь раньше просьбы, приходят в прежней плотности, потом — в новой.
    let period = clip.frame_period();
    let mut seen_new = false;
    for _ in 0..200 {
        if let Some((_, w, h, scale)) = clip.next_pixels(period) {
            assert_eq!(w, 190 * scale / 2, "размер сходится с плотностью");
            assert_eq!(h, 104 * scale / 2);
            seen_new |= scale == 4;
        } else {
            std::thread::sleep(Duration::from_millis(2));
        }
        if seen_new {
            break;
        }
    }
    assert!(seen_new, "поток-декодер перешёл на просимую плотность");
    // Без HD-холста (множитель 1) кадр уменьшается усреднением до размера оригинала.
    clip.set_output_scale(1);
    let mut small = false;
    for _ in 0..200 {
        if let Some((_, w, h, scale)) = clip.next_pixels(period) {
            if scale == 1 {
                assert_eq!((w, h), (95, 52));
                small = true;
                break;
            }
        } else {
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    assert!(small);
}

#[test]
fn audio_comes_from_the_hd_file() {
    let rig = Rig::new("audio");
    rig.put(&fake_bik(95, 52, 15, 1, 250), "tiny_x2.mkv", None);
    let clip = rig.open().expect("открылся");
    let mut audio = clip.hd_audio().expect("в файле звук");
    let format = audio.format().expect("формат");
    assert_eq!((format.rate, format.channels), (22050, 1));
    let mut total = 0;
    while let Some(chunk) = audio.next_chunk().unwrap() {
        total += chunk.len();
    }
    assert_eq!(total, 11_025);
    // Файл без звука — ролик немой, а не откат на звук `.bik`.
    let rig = Rig::new("silent");
    rig.put(&fake_bik(95, 52, 15, 1, 250), "tiny_x4.mkv", None);
    assert!(rig.open().expect("открылся").hd_audio().is_none());
}

/// Настоящие HD-ролики по описи слоя `kdrport_hd/<игра>/`: каждый открывается как HD, кадров ровно столько же, сколько в `.bik`, звук (если он есть у `.bik`) — того же числа отсчётов. Корень слоя — `<игра>/kdrport_hd` или каталог `KDR_HD_VIDEO_ROOT` с подкаталогами `kdr/` и `vz/` (только unix: подставляется ссылкой). Нет ни одного HD-ролика — пропуск. Длинные фильмы (больше 700 кадров) не гоняются.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn real_hd_files_open_and_play_in_full() {
    let override_root = std::env::var_os("KDR_HD_VIDEO_ROOT").map(PathBuf::from);
    let mut checked = 0;
    let games = [
        (Some(crate::testkit::game_dir()), "kdr"),
        (crate::testkit::stock_dir(), "vz"),
    ];
    for (game, sub) in games {
        let Some(game) = game else { continue };
        let hd_root = override_root
            .clone()
            .unwrap_or_else(|| game.join("kdrport_hd"));
        let Ok(manifest) = std::fs::read_to_string(hd_root.join(sub).join("hd_manifest.txt"))
        else {
            continue;
        };
        // Слой подставляется как `<tmp>/kdrport_hd` рядом с пустым `<tmp>/kdrport_update`.
        let tmp = std::env::temp_dir().join(format!("kdr-real-hd-{}-{sub}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("kdrport_update")).unwrap();
        let assets = if override_root.is_some() {
            #[cfg(unix)]
            std::os::unix::fs::symlink(&hd_root, tmp.join("kdrport_hd")).unwrap();
            Assets::with_update_dirs(game.clone(), "", &[tmp.join("kdrport_update")])
        } else {
            Assets::with_update_dirs(game.clone(), "", &[])
        };
        for line in manifest.lines() {
            let Some((_, logical)) = line.split_once('\t') else {
                continue;
            };
            let logical = logical.trim();
            if !logical.ends_with(".bik")
                || !hd_root
                    .join(sub)
                    .join(logical.replace(".bik", ".mkv"))
                    .is_file()
            {
                continue;
            }
            let bik = assets.asset(logical);
            let header = bink::Video::open(&bik).expect("оригинал").header().clone();
            if header.frames > 700 {
                continue;
            }
            let _hd = crate::data::hd::force_hd_art(true);
            let mut clip = ClipSource::open_logical(&assets, logical, &bik)
                .unwrap_or_else(|| panic!("{logical}: не открылся"));
            assert!(clip.is_hd(), "{logical}: взят оригинал (причина в журнале)");
            let scale = clip.scale();
            let (_, w, h) = clip.next_rgba(Duration::ZERO).expect("первый кадр");
            assert_eq!(
                (w, h),
                (header.width * scale, header.height * scale),
                "{logical}"
            );
            assert_eq!(
                1 + pull(&mut clip, 100_000),
                header.frames as usize,
                "{logical}: кадров"
            );
            if !header.audio.is_empty() {
                let mut audio = clip
                    .hd_audio()
                    .unwrap_or_else(|| panic!("{logical}: нет звука"));
                let mut total = 0;
                while let Some(chunk) = audio.next_chunk().unwrap() {
                    total += chunk.len();
                }
                let want = muffle::decode::decode_bytes(std::fs::read(&bik).unwrap(), Some("bik"))
                    .expect("звук .bik")
                    .samples
                    .len();
                assert_eq!(total, want, "{logical}: отсчётов звука");
            }
            checked += 1;
            eprintln!(
                "{logical}: {w}x{h} (x{scale}), {} кадров — ок",
                header.frames
            );
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }
    if checked == 0 {
        crate::testkit::skip::no_data("нет HD-роликов в kdrport_hd (и KDR_HD_VIDEO_ROOT не задан)");
    }
}

#[test]
fn rate_tag_is_compared_as_a_fraction() {
    // 30/2 и 15/1 — одна частота.
    let rig = Rig::new("fraction");
    rig.put(&fake_bik(95, 52, 30, 2, 250), "tiny_x2.mkv", None);
    assert!(rig.open().expect("открылся").is_hd());
    // 15000/1001 отличается от 15/1 на тысячную: по тегу это другая частота (одной длительности кадра хватило бы пропустить).
    let rig = Rig::new("fraction-off");
    rig.put(&fake_bik(95, 52, 15000, 1001, 250), "tiny_x2.mkv", None);
    assert!(!rig.open().expect("оригинал").is_hd());
}
