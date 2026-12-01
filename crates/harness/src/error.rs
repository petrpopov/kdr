//! Ошибки хоста и прогона: окружение (корень игры, wgpu) и запись PNG. Тексты идут в отчёты
//! как есть, поэтому формулировки сохранены.
use std::path::PathBuf;

/// Что пошло не так вне самого сценария.
#[derive(Debug, thiserror::Error)]
pub enum HarnessError {
    /// Каталог игры не существует.
    #[error(
        "корень игры не найден: {} -- прогон сценариев требует KDR_GAME_DIR с реальными данными",
        .0.display()
    )]
    GameDirMissing(PathBuf),
    /// Не заданы ни `KDR_GAME_DIR`, ни `KDR_REMASTER_DIR`: зашитого пути машины разработчика у
    /// прогонщика нет.
    #[error(
        "не заданы ни KDR_GAME_DIR, ни KDR_REMASTER_DIR -- прогон сценариев требует папку игры \
         (см. docs/archive/DEVELOPMENT.md)"
    )]
    GameDirNotSet,
    /// wgpu не нашёл адаптер.
    #[error("wgpu-адаптер не поднялся")]
    NoGpuAdapter,
    /// wgpu не создал устройство.
    #[error("wgpu-устройство не поднялось: {0}")]
    GpuDevice(#[from] wgpu::RequestDeviceError),
    /// Для снимка кадра игры сцена оказалась холстом.
    #[error("кадр игры ждали, а сцена — Canvas")]
    ExpectedGameFrame,
    /// Не создался каталог для PNG.
    #[error("не создать каталог {}: {source}", .path.display())]
    CreateDir {
        path: PathBuf,
        source: std::io::Error,
    },
    /// Не создался файл PNG.
    #[error("не создать {}: {source}", .path.display())]
    CreateFile {
        path: PathBuf,
        source: std::io::Error,
    },
    /// Кодек не записал заголовок PNG.
    #[error("PNG-заголовок не записался: {0}")]
    PngHeader(png::EncodingError),
    /// Кодек не записал данные PNG.
    #[error("PNG-данные не записались: {0}")]
    PngData(png::EncodingError),
}
