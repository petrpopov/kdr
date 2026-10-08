//! Логика игрового хоста без платформы: ни окон, ни GPU, ни кодеков. Проверяется оракулом на macOS.
#![forbid(unsafe_code)]

pub mod boot;
pub mod cli;
pub mod config;
pub mod debug_port;
pub mod log;
pub mod logging;
