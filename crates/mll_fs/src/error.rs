//! Типизированная ошибка файловой подсистемы. Тексты сообщений сохранены дословно
//! (их читают логи и тесты), поэтому `to_string()` даёт ровно прежние строки.
use std::io;

/// Ошибка виртуальной файловой системы: чтение/разбор `.pak`, inflate, диск.
#[derive(Debug, thiserror::Error)]
pub enum FsError {
    #[error("inflate: {0}")]
    Inflate(String),
    #[error("inflate: size mismatch (got {got}, want {want})")]
    InflateSize { got: usize, want: usize },

    #[error("zip: too small for EOCD")]
    ZipTooSmall,
    #[error("zip: End-Of-Central-Directory not found")]
    ZipNoEocd,
    #[error("zip: bad cd size")]
    ZipBadCdSize,
    #[error("zip: central directory out of bounds")]
    ZipCentralOutOfBounds,
    #[error("zip: truncated central header")]
    ZipTruncatedHeader,
    #[error("zip: bad central signature")]
    ZipBadSignature,
    #[error("zip: name out of bounds")]
    ZipNameOutOfBounds,

    #[error("system: file not found: {path}")]
    SystemNotFound { path: String },

    #[error("pak: cannot {action} {path}: {source}")]
    PakIo {
        action: &'static str,
        path: String,
        #[source]
        source: io::Error,
    },
    #[error("pak: too small to be an archive: {path}")]
    PakTooSmall { path: String },
    #[error("pak: no end-of-central-directory in {path}")]
    PakNoEocd { path: String },
    #[error("pak: central directory out of bounds: {path}")]
    PakCentralOutOfBounds { path: String },
    /// Ошибка разбора центрального каталога внутри файла `path`.
    #[error("pak: {path}: {source}")]
    PakCentral {
        path: String,
        #[source]
        source: Box<FsError>,
    },
    #[error("pak: offset overflow")]
    PakOffsetOverflow,
    #[error("pak: file data out of bounds")]
    PakBytesOutOfBounds,
    #[error("pak: file lock poisoned")]
    PakLockPoisoned,
    #[error("pak: seek failed: {0}")]
    PakSeekFailed(#[source] io::Error),
    #[error("pak: read failed: {0}")]
    PakReadFailed(#[source] io::Error),
    #[error("pak: entry not found: {name}")]
    PakNotFound { name: String },
    #[error("pak: is a directory: {name}")]
    PakIsDirectory { name: String },
    #[error("pak: local header out of bounds")]
    PakLocalHeaderOutOfBounds,
    #[error("pak: bad local header signature: {name}")]
    PakBadLocalSignature { name: String },
    #[error("pak: file data out of bounds: {name}")]
    PakDataOutOfBounds { name: String },
    #[error("pak: encrypted data too short: {name}")]
    PakEncryptedTooShort { name: String },
    #[error("pak: wrong password / bad header for: {name}")]
    PakWrongPassword { name: String },
    #[error("pak: no known key fits (unknown game version password): {path}")]
    PakUnknownKey { path: String },
    #[error("pak: unknown compression method {method} for: {name}")]
    PakUnknownMethod { method: u16, name: String },
    #[error("pak: size mismatch for: {name}")]
    PakSizeMismatch { name: String },
    #[error("pak: CRC-32 mismatch for: {name}")]
    PakCrcMismatch { name: String },

    #[error("fs: can't create input file stream: {0}")]
    OpenInput(#[source] io::Error),
    #[error("fs: can't create output file stream: {0}")]
    OpenOutput(#[source] io::Error),
    #[error("{0}")]
    Io(#[source] io::Error),
    #[error("fs: can't write into archive")]
    ArchiveWrite,
    #[error("fs: can't create dir in archive")]
    ArchiveMakeDir,
    #[error("fs: can't delete file in archive")]
    ArchiveDelete,
}

/// Результат операций файловой подсистемы.
pub type FsResult<T> = Result<T, FsError>;
