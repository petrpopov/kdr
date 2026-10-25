//! Логика игрового хоста без платформы: ни окон, ни GPU, ни кодеков. Проверяется оракулом на macOS.
#![forbid(unsafe_code)]

pub mod boot;
pub mod boot_clock;
pub mod browser;
pub mod cli;
pub mod config;
pub mod config_sync;
pub mod consts;
pub mod debug_port;
pub mod dev_mode;
pub mod game_dir;
pub mod log;
pub mod logging;
pub mod scanner_mode;
pub mod tuning;
pub mod yolo;
pub mod yolo_gear;
