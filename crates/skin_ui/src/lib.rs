//! Reusable cross-platform skinned shaped-window toolkit.
//! Safe Rust throughout, with a single exception: one small `#[cfg(target_os = "macos")]` `unsafe`
//! block in `window` sets the Dock icon via AppKit (`objc2`). Everything else — the compositor,
//! widgets, the winit + wgpu presentation — uses only safe APIs. (`unsafe` is permitted only because
//! the default `cpal-audio` build lifts the `forbid(unsafe_code)` below.)
// `deny`, а не `forbid`: единственное разрешённое место — `scene::open_pipeline_cache` (вызов wgpu, помеченный `unsafe` из-за чтения чужих данных кеша).
#![cfg_attr(not(feature = "cpal-audio"), deny(unsafe_code))]

pub mod app;
#[cfg(feature = "cpal-audio")]
pub mod audio;
pub mod backdrop;
pub mod boot;
pub mod frame_limiter;
pub mod frame_shots;
pub mod frame_target;
pub mod loop_stats;
pub mod pointer_edge;
pub mod raster;
pub mod scene;
pub mod shape;
pub mod text;
pub mod tga;
pub mod tick_clock;
pub mod widget;
pub mod window;
