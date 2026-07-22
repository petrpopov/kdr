//! `mll_fs` — cross-platform Rust reimplementation of the KDR engine's virtual
//! filesystem / `.pak` reader. Behavior-faithful to the stock 1.64 `mll_fs.dll`,
//! verified by the differential oracle (see `oracle/`, `recon/RECON.md`).
#![forbid(unsafe_code)]

pub mod crc32;
pub mod file_id;
pub mod fs_path;
pub mod hdd;
pub mod inflate;
pub mod mask;
pub mod pak;
pub mod sub_fs;
pub mod zip_archive;
pub mod zipcrypto;

pub use file_id::FileId;
pub use fs_path::FsPath;
pub use hdd::HddSubFs;
pub use mask::Mask;
pub use pak::PakReader;
pub use sub_fs::SubFs;
pub use zip_archive::ZipEntry;
