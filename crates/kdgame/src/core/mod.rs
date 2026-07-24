//! Platform-free game-host logic — no windowing, GPU, or codec deps. Oracle-tested on macOS.
#![forbid(unsafe_code)]

pub mod boot;
pub mod cli;
pub mod config;
pub mod menu;
