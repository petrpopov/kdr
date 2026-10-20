//! Выбор источника ролика: исходный `.bik` игры или перекодированный `.h264` рядом.
//!
//! Порядок: СНАЧАЛА `.bik`. Это файл самой игры, он есть у любого, кто поставил игру
//! установщиком; у него точная частота кадров (перекодировка хранила её целым числом в
//! `<clip>.fps` и портила дробные: `1199/50` у `pub_logo` ВЗ превращалось в «1199 к/с»), родной
//! размер и звук в том же файле. `.h264` берётся, только если `.bik` нет рядом или он не
//! разбирается — так старые каталоги, где остались лишь перекодированные файлы, продолжают
//! работать.
use super::{BinkSource, Openh264Source};
use skin_ui::scene::FrameSource;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Ролик из любого поддержанного источника.
pub enum ClipSource {
    Bink(Box<BinkSource>),
    H264(Box<Openh264Source>),
}

/// Соседний файл с другим расширением; регистр расширения перебирается (`.bik`/`.BIK`) —
/// на файловых системах с учётом регистра имя в данных и на диске могут расходиться.
fn sibling(path: &Path, ext: &str) -> Option<PathBuf> {
    [ext.to_owned(), ext.to_ascii_uppercase()]
        .into_iter()
        .map(|e| path.with_extension(e))
        .find(|p| p.is_file())
}

impl ClipSource {
    /// Открыть ролик по пути к `.bik` (или к любому соседнему файлу с тем же именем).
    pub fn open(path: &Path) -> Option<Self> {
        if let Some(source) = sibling(path, "bik").and_then(|p| BinkSource::open(&p)) {
            return Some(Self::Bink(Box::new(source)));
        }
        sibling(path, "h264")
            .and_then(|p| Openh264Source::open(&p))
            .map(|s| Self::H264(Box::new(s)))
    }

    /// Играет ли ролик прямо из `.bik`.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn is_bink(&self) -> bool {
        matches!(self, Self::Bink(_))
    }

    /// Builder: по концу ролика начинать сначала.
    pub fn looping(self, on: bool) -> Self {
        match self {
            Self::Bink(s) => Self::Bink(Box::new(s.looping(on))),
            Self::H264(s) => Self::H264(Box::new(s.looping(on))),
        }
    }

    /// Период кадра.
    pub fn frame_period(&self) -> Duration {
        match self {
            Self::Bink(s) => s.frame_period(),
            Self::H264(s) => s.frame_period(),
        }
    }
}

impl FrameSource for ClipSource {
    fn next_rgba(&mut self, dt: Duration) -> Option<(&[u8], u32, u32)> {
        match self {
            Self::Bink(s) => s.next_rgba(dt),
            Self::H264(s) => s.next_rgba(dt),
        }
    }
    fn finished(&self) -> bool {
        match self {
            Self::Bink(s) => s.finished(),
            Self::H264(s) => s.finished(),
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

    /// Сквозной, по данным: `.bik` берётся первым, даже если рядом лежит `.h264`; родной
    /// размер bink1 — 95×52, темп — 15 к/с из заголовка.
    #[test]
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    fn prefers_the_bik_and_reports_native_size() {
        let path = game().join("binks-kdr/bink1.bik");
        if !path.is_file() {
            crate::testkit::skip::no_data(path.display());
            return;
        }
        let mut clip = ClipSource::open(&path).expect("открылся");
        assert!(clip.is_bink());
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

    /// Нет ни `.bik`, ни `.h264` — `None`, а не паника.
    #[test]
    fn missing_clip_is_none() {
        assert!(ClipSource::open(Path::new("/nonexistent/dir/clip.bik")).is_none());
    }
}
