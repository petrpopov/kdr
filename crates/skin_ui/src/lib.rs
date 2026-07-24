//! Reusable cross-platform skinned shaped-window toolkit.
//! Pure safe Rust: the `window` module presents through winit + wgpu (both safe APIs), so the
//! crate contains no `unsafe` blocks anywhere.
#![cfg_attr(not(feature = "cpal-audio"), forbid(unsafe_code))]

pub mod app;
#[cfg(feature = "cpal-audio")]
pub mod audio;
pub mod raster;
pub mod shape;
pub mod text;
pub mod tga;
pub mod widget;
pub mod window;
