//! Логика игрового хоста без платформы: ни окон, ни GPU, ни кодеков. Проверяется оракулом на macOS.
#![forbid(unsafe_code)]

pub mod boot;
pub mod cli;
pub mod config;
pub mod menu;
