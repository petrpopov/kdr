//! Видео роликов игры как `skin_ui::FrameSource` (бывший крейт `video`).
//!
//! Ролик — исходный `.bik` игры, декодер на чистом Rust (крейт `bink`, [`BinkSource`]).
//! Открывает его [`ClipSource::open`].
pub mod bink_source;
pub mod source;
pub use bink_source::BinkSource;
pub use source::ClipSource;
