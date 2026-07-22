#![forbid(unsafe_code)]
//! `Storage` — the engine's persistent-object serialization framework (port of `Storage.dll`).
//! See `recon/RECON.md` and `recon/FORMAT.md`.

pub mod class_info;
pub mod error;
pub mod persistent;
pub mod registry;
pub mod repository;
pub mod slot;
pub mod version;

pub use error::{Result, StorageError};
pub use repository::Repository;
pub use version::Version;
