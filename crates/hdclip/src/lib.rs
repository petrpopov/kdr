//! HD-ролики игры: контейнер Matroska с видео AV1 (8 бит, 4:2:0) и звуком FLAC, всё на чистом
//! Rust — без ffmpeg и без системных библиотек.
//!
//! - [`mkv`] — разбор контейнера: [`mkv::probe`], [`mkv::VideoReader`], [`mkv::AudioReader`];
//! - [`av1`] — декодер AV1 (`rav1d`), кадр сразу в пиксели `0xAARRGGBB`;
//! - [`color`] — перевод YUV 4:2:0 в пиксели `0xAARRGGBB`;
//! - [`resize`] — изменение размера кадра в целое число раз.
pub mod av1;
pub mod color;
pub mod mkv;
pub mod resize;

/// Свой пул потоков для работы с пикселями кадра (перевод цвета, изменение размера): кадр сцены считается на общем пуле `rayon`, и фоновый поток ролика не должен отнимать у него ядра. Не больше четырёх потоков и не меньше двух.
pub(crate) fn pixel_pool() -> &'static rayon::ThreadPool {
    static POOL: std::sync::OnceLock<rayon::ThreadPool> = std::sync::OnceLock::new();
    POOL.get_or_init(|| {
        let cores = std::thread::available_parallelism().map_or(2, std::num::NonZeroUsize::get);
        rayon::ThreadPoolBuilder::new()
            .num_threads((cores / 3).clamp(2, 4))
            .thread_name(|i| format!("hdclip-pixels-{i}"))
            .build()
            .expect("пул потоков")
    })
}

/// Ошибка разбора или декодирования HD-ролика.
#[derive(Debug)]
pub enum Error {
    Io(std::io::Error),
    /// Контейнер Matroska.
    Mkv(String),
    /// Декодер AV1.
    Av1(String),
    /// Звук FLAC.
    Flac(String),
    /// В файле нет нужной дорожки или кодек не тот.
    Unsupported(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "ввод-вывод: {e}"),
            Self::Mkv(s) => write!(f, "Matroska: {s}"),
            Self::Av1(s) => write!(f, "AV1: {s}"),
            Self::Flac(s) => write!(f, "FLAC: {s}"),
            Self::Unsupported(s) => write!(f, "не поддерживается: {s}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<matroska_demuxer::DemuxError> for Error {
    fn from(e: matroska_demuxer::DemuxError) -> Self {
        Self::Mkv(e.to_string())
    }
}
