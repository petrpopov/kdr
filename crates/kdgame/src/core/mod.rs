//! Логика игрового хоста без платформы: ни окон, ни GPU, ни кодеков. Проверяется оракулом на macOS.
#![forbid(unsafe_code)]

pub mod boot;
pub mod cli;
pub mod config;
pub mod config_sync;
pub mod debug_port;
pub mod dev_mode;
pub mod log;
pub mod logging;
pub mod yolo;
pub mod yolo_gear;
