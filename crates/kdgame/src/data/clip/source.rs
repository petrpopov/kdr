//! Ролик как `FrameSource`: исходный `.bik` игры, декодер `bink`.
//!
//! У `.bik` точная частота кадров, родной размер и звук в том же файле.
use super::BinkSource;
use skin_ui::scene::FrameSource;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Ролик игры.
pub struct ClipSource(Box<BinkSource>);

/// Файл с расширением `.bik` в любом регистре (`.bik`/`.BIK`): на файловых системах с учётом
/// регистра имя в данных и на диске могут расходиться.
fn bik_path(path: &Path) -> Option<PathBuf> {
    ["bik", "BIK"]
        .into_iter()
        .map(|e| path.with_extension(e))
        .find(|p| p.is_file())
}

impl ClipSource {
    /// Открыть ролик по пути к `.bik` (или к любому соседнему файлу с тем же именем).
    pub fn open(path: &Path) -> Option<Self> {
        bik_path(path)
            .and_then(|p| BinkSource::open(&p))
            .map(|s| Self(Box::new(s)))
    }

    /// Builder: по концу ролика начинать сначала.
    pub fn looping(self, on: bool) -> Self {
        Self(Box::new(self.0.looping(on)))
    }

    /// Период кадра.
    pub fn frame_period(&self) -> Duration {
        self.0.frame_period()
    }
}

impl FrameSource for ClipSource {
    fn next_rgba(&mut self, dt: Duration) -> Option<(&[u8], u32, u32)> {
        self.0.next_rgba(dt)
    }
    fn finished(&self) -> bool {
        self.0.finished()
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
