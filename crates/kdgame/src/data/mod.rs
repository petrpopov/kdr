//! Слой данных: чтение игровых файлов (оверлеи, паки) и разбор их форматов. Выше `core`, ниже `model`.
pub mod clip;
pub mod convert_pc18;
pub mod hd;
pub mod level;
pub mod locale;
pub mod locale2;
pub mod memo;
pub mod str_res;
pub mod table;
pub mod tables;
pub mod vfs;

pub(crate) use vfs::normalize_logical;
pub use vfs::Assets;
