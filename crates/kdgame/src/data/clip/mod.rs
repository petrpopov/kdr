//! Видео роликов игры как `skin_ui::FrameSource` (бывший крейт `video`).
//!
//! Ролик — исходный `.bik` игры, декодер на чистом Rust (крейт `bink`, [`BinkSource`]), или его
//! HD-версия (AV1 + FLAC в Matroska, крейт `hdclip`, [`HdSource`]). Открывает их [`ClipSource`].
pub mod bink_source;
pub mod hd_source;
pub mod source;
pub use bink_source::BinkSource;
pub use hd_source::HdSource;
pub use source::ClipSource;
#[cfg(test)]
pub(crate) mod hd_tests;
