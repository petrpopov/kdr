//! Ролик как `FrameSource`: HD-файл (AV1 + FLAC, [`HdSource`]) или исходный `.bik` игры (декодер
//! `bink`, [`BinkSource`]).
//!
//! HD-ролик берётся, когда включена опция HD-картинок, файл лежит в `kdrport_hd/` под тем же
//! логическим именем с расширением `.mkv`, опись называет сумму ИМЕННО того `.bik`, который
//! открывает игра ([`crate::data::hd::source_matches`]), а кадр ровно в 2 или 4 раза больше
//! оригинала с той же частотой. Иначе — оригинал (причина в журнале).
use super::{BinkSource, HdSource};
use crate::data::vfs::Assets;
use skin_ui::scene::{FramePixels, FrameSource};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Допустимые множители HD-ролика к оригиналу.
const HD_SCALES: [u32; 2] = [2, 4];
/// Во сколько раз длительность кадра в файле может разойтись с `.bik`: Matroska хранит её целым числом наносекунд.
const PERIOD_TOLERANCE: f64 = 0.001;

/// Ролик игры.
pub enum ClipSource {
    Bink(Box<BinkSource>),
    Hd(Box<HdSource>),
}

/// Файл с расширением `.bik` в любом регистре (`.bik`/`.BIK`): на файловых системах с учётом
/// регистра имя в данных и на диске могут расходиться.
fn bik_path(path: &Path) -> Option<PathBuf> {
    ["bik", "BIK"]
        .into_iter()
        .map(|e| path.with_extension(e))
        .find(|p| p.is_file())
}

/// CRC32 файла потоком: ролик в 120 МБ в памяти не держится.
fn file_crc(path: &Path) -> Option<u32> {
    use std::io::Read as _;
    let mut file = std::fs::File::open(path).ok()?;
    let mut hasher = crc32fast::Hasher::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            return Some(hasher.finalize());
        }
        hasher.update(&buf[..n]);
    }
}

/// Логическое имя `.bik` → логическое имя его HD-файла.
fn hd_logical(logical: &str) -> String {
    match logical.rsplit_once('.') {
        Some((stem, ext)) if !ext.contains(['/', '\\']) => format!("{stem}.mkv"),
        _ => format!("{logical}.mkv"),
    }
}

/// HD-версия ролика `logical` (логическое имя его `.bik`), если она есть и подходит; `bik` — путь к самому `.bik`.
fn open_hd(assets: &Assets, logical: &str, bik: &Path) -> Option<HdSource> {
    if !crate::data::hd::hd_art_enabled() {
        return None;
    }
    let path = assets.hd_picture(&hd_logical(logical))?;
    if !crate::data::hd::source_matches(assets, logical, &path, file_crc(bik)?) {
        return None;
    }
    let warn = |why: &str| eprintln!("kdrport hd: {}: {why}; берётся оригинал", path.display());
    let header = match bink::Video::open(bik) {
        Ok(video) => video.header().clone(),
        Err(_) => return None,
    };
    let info = match hdclip::mkv::probe(&path) {
        Ok(info) => info,
        Err(e) => {
            warn(&e.to_string());
            return None;
        }
    };
    let scale = info.width / header.width.max(1);
    if !HD_SCALES.contains(&scale)
        || info.width != header.width * scale
        || info.height != header.height * scale
    {
        warn(&format!(
            "{}x{}, нужно {}x{} в 2 или 4 раза больше оригинала",
            info.width, info.height, header.width, header.height
        ));
        return None;
    }
    let period = header.frame_seconds();
    if let Some((num, den)) = info.frame_rate {
        // Точная частота из тега: должна совпасть с частотой `.bik` как дробь (600/61 не равно 10/1).
        if u64::from(num) * u64::from(header.fps_den) != u64::from(den) * u64::from(header.fps_num)
        {
            warn(&format!(
                "частота {num}/{den}, у оригинала {}/{}",
                header.fps_num, header.fps_den
            ));
            return None;
        }
    } else if let Some(ns) = info.frame_ns {
        // Тега нет: частота только из длительности кадра в наносекундах (с округлением).
        let have = ns as f64 / 1e9;
        if (have - period).abs() > period * PERIOD_TOLERANCE {
            warn(&format!(
                "кадр длится {have:.5} с, у оригинала {period:.5} с"
            ));
            return None;
        }
    }
    if let Some(secs) = info.duration_secs {
        let want = f64::from(header.frames) * period;
        if (secs - want).abs() > period * 1.5 {
            warn(&format!(
                "длится {secs:.2} с, у оригинала {want:.2} с ({} кадров)",
                header.frames
            ));
            return None;
        }
    }
    HdSource::open(
        &path,
        (info.width, info.height),
        scale,
        Duration::from_secs_f64(period),
    )
}

impl ClipSource {
    /// Открыть ролик по пути к `.bik` (или к любому соседнему файлу с тем же именем): всегда оригинал, без HD.
    pub fn open(path: &Path) -> Option<Self> {
        bik_path(path)
            .and_then(|p| BinkSource::open(&p))
            .map(|s| Self::Bink(Box::new(s)))
    }

    /// Ролик `.bik` с логическим именем `logical` (`video/episode1.bik`, `binks-kdr/rain.bik`) по пути `path`: HD-версия, если подходит, иначе оригинал.
    pub fn open_logical(assets: &Assets, logical: &str, path: &Path) -> Option<Self> {
        if let Some(bik) = bik_path(path) {
            if let Some(hd) = open_hd(assets, logical, &bik) {
                return Some(Self::Hd(Box::new(hd)));
            }
        }
        Self::open(path)
    }

    /// Фильм по логическому имени (`episode1`): [`Assets::film`] плюс HD.
    pub fn open_film(assets: &Assets, name: &str) -> Option<Self> {
        Self::open_logical(assets, &format!("video/{name}.bik"), &assets.film(name))
    }

    /// Ролик по ссылке `.bik` из листа интерфейса (`binks-kdr/rain.bik`): [`Assets::clip`] плюс HD.
    pub fn open_clip(assets: &Assets, rel: &str) -> Option<Self> {
        Self::open_logical(assets, rel, &assets.clip(rel))
    }

    /// Builder: по концу ролика начинать сначала.
    pub fn looping(self, on: bool) -> Self {
        match self {
            Self::Bink(s) => Self::Bink(Box::new(s.looping(on))),
            Self::Hd(s) => Self::Hd(Box::new(s.looping(on))),
        }
    }

    /// Период кадра.
    pub fn frame_period(&self) -> Duration {
        match self {
            Self::Bink(s) => s.frame_period(),
            Self::Hd(s) => s.frame_period(),
        }
    }

    /// HD-ролик ли это.
    #[must_use]
    pub fn is_hd(&self) -> bool {
        matches!(self, Self::Hd(_))
    }

    /// Звук из самого HD-файла; у `.bik` — `None` (его дорожку берёт `muffle` из исходного `.bik`, [`Assets::film_audio`]).
    #[must_use]
    pub fn hd_audio(&self) -> Option<Box<dyn muffle::SampleStream>> {
        match self {
            Self::Bink(_) => None,
            Self::Hd(s) => s.audio(),
        }
    }
}

impl FrameSource for ClipSource {
    fn next_rgba(&mut self, dt: Duration) -> Option<(&[u8], u32, u32)> {
        match self {
            Self::Bink(s) => s.next_rgba(dt),
            Self::Hd(s) => s.next_rgba(dt),
        }
    }
    fn next_pixels(&mut self, dt: Duration) -> Option<(FramePixels<'_>, u32, u32, u32)> {
        match self {
            Self::Bink(s) => s.next_pixels(dt),
            Self::Hd(s) => s.next_pixels(dt),
        }
    }
    fn finished(&self) -> bool {
        match self {
            Self::Bink(s) => s.finished(),
            Self::Hd(s) => s.finished(),
        }
    }
    fn scale(&self) -> u32 {
        match self {
            Self::Bink(_) => 1,
            Self::Hd(s) => s.scale(),
        }
    }
    fn set_output_scale(&mut self, scale: u32) {
        if let Self::Hd(s) = self {
            s.set_output_scale(scale);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Папка игры ([`crate::testkit::game_dir`]: без установки тест слоя `scene` падает).
    fn game() -> std::path::PathBuf {
        crate::testkit::game_dir()
    }

    /// Сквозной, по данным: родной размер bink1 — 95×52, темп — 15 к/с из заголовка.
    #[test]
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    fn opens_the_bik_and_reports_native_size() {
        let path = game().join("binks-kdr/bink1.bik");
        if !path.is_file() {
            crate::testkit::skip::no_data(path.display());
            return;
        }
        let mut clip = ClipSource::open(&path).expect("открылся");
        assert_eq!(clip.frame_period(), Duration::from_secs_f64(1.0 / 15.0));
        let (buf, w, h) = clip.next_rgba(Duration::ZERO).expect("первый кадр");
        assert_eq!((w, h), (95, 52));
        assert_eq!(buf.len(), 95 * 52 * 4);
    }

    /// Петля не кончается: тянем больше кадров, чем в ролике.
    #[test]
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    fn looping_bink_never_finishes() {
        let path = game().join("binks-kdr/sign.bik");
        if !path.is_file() {
            crate::testkit::skip::no_data(path.display());
            return;
        }
        let mut clip = ClipSource::open(&path).unwrap().looping(true);
        let period = clip.frame_period();
        let mut got = 0;
        for _ in 0..50 {
            if clip.next_rgba(period).is_some() {
                got += 1;
            }
            assert!(!clip.finished());
        }
        assert_eq!(got, 50, "ролик в 10 кадров обязан крутиться по кругу");
    }

    /// Без петли ролик кончается ровно на своём числе кадров.
    #[test]
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    fn plain_bink_ends_after_its_frames() {
        let path = game().join("binks-kdr/sign.bik");
        if !path.is_file() {
            crate::testkit::skip::no_data(path.display());
            return;
        }
        let mut clip = ClipSource::open(&path).unwrap();
        let period = clip.frame_period();
        let mut got = 0;
        while clip.next_rgba(period).is_some() {
            got += 1;
        }
        assert!(clip.finished());
        assert_eq!(got, 10);
    }

    /// Нет `.bik` — `None`, а не паника.
    #[test]
    fn missing_clip_is_none() {
        assert!(ClipSource::open(Path::new("/nonexistent/dir/clip.bik")).is_none());
    }
}
