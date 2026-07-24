use mll_core::io::StreamError;
use std::error::Error;
use std::fmt;

/// Errors from (de)serializing a `Repository`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorageError {
    /// On restore, the stream's repository tag differs from ours.
    WrongTag { expected: String, got: String },
    /// On restore, the stream's major version differs from ours.
    WrongVersion { expected: u32, got: u32 },
    /// A serialized class name has no registered class.
    UnknownClass(String),
    /// A count, RLE run, blob boundary, or typed body violates the repository framing.
    Malformed(&'static str),
    /// The stream ended or was malformed.
    Stream(StreamError),
}

impl From<StreamError> for StorageError {
    fn from(e: StreamError) -> Self {
        Self::Stream(e)
    }
}

impl fmt::Display for StorageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WrongTag { expected, got } => write!(f, "expected tag {expected:?}, got {got:?}"),
            Self::WrongVersion { expected, got } => {
                write!(f, "expected major version {expected}, got {got}")
            }
            Self::UnknownClass(name) => write!(f, "unknown class {name:?}"),
            Self::Malformed(detail) => write!(f, "malformed repository: {detail}"),
            Self::Stream(error) => write!(f, "stream error: {error:?}"),
        }
    }
}

impl Error for StorageError {}

pub type Result<T> = std::result::Result<T, StorageError>;
