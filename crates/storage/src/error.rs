use mll_core::io::StreamError;

/// Errors from (de)serializing a `Repository`.
#[derive(Debug, PartialEq, Eq)]
pub enum StorageError {
    /// On restore, the stream's repository tag differs from ours.
    WrongTag { expected: String, got: String },
    /// On restore, the stream's major version differs from ours.
    WrongVersion { expected: u32, got: u32 },
    /// A serialized class name has no registered class.
    UnknownClass(String),
    /// The stream ended or was malformed.
    Stream(StreamError),
}

impl From<StreamError> for StorageError {
    fn from(e: StreamError) -> Self {
        StorageError::Stream(e)
    }
}

pub type Result<T> = std::result::Result<T, StorageError>;
