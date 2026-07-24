//! Reusable cross-platform skinned shaped-window toolkit.
//! Logic is safe Rust; `unsafe` is confined to `window` (the winit/softbuffer surface).
#![cfg_attr(not(feature = "cpal-audio"), forbid(unsafe_code))]

pub mod raster;
pub mod shape;
pub mod tga;
pub mod text;
pub mod widget;
#[cfg(feature = "cpal-audio")]
pub mod audio;
pub mod window;
pub mod app;
