//! `mll_fs` — cross-platform Rust reimplementation of the KDR engine's virtual
//! filesystem / `.pak` reader. Behavior-faithful to the stock 1.64 `mll_fs.dll`,
//! verified by the differential oracle (see `oracle/`, `recon/RECON.md`).
#![forbid(unsafe_code)]

pub mod crc32;
pub mod zipcrypto;
pub mod inflate;
pub mod zip_archive;
pub mod pak;
pub mod fs_path;
pub mod mask;

pub use fs_path::FsPath;
pub use mask::Mask;
pub use pak::PakReader;
pub use zip_archive::ZipEntry;
