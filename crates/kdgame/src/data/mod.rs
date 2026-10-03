//! Слой данных: чтение игровых файлов (оверлеи, паки) и разбор их форматов. Выше `core`, ниже `model`.
pub mod vfs;

pub(crate) use vfs::normalize_logical;
pub use vfs::Assets;
