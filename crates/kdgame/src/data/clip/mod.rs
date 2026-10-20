//! Видео роликов игры как `skin_ui::FrameSource` (бывший крейт `video`).
//!
//! Основной путь — исходные `.bik` игры, декодер на чистом Rust (крейт `bink`, [`BinkSource`]).
//! Запасной — перекодированные заранее `.h264` (openh264, [`Openh264Source`]): берётся, только
//! если `.bik` рядом нет или он не разбирается. Выбор — [`ClipSource::open`].
pub mod bink_source;
pub mod openh264_source;
pub mod source;
pub use bink_source::BinkSource;
pub use openh264_source::Openh264Source;
pub use source::ClipSource;
