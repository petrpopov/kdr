//! kdgame — the KDR/ВЗ:ПИ 1.64 engine host, ported cross-platform.
//! Milestone 1: boot → intro films → main menu. See
//! docs/superpowers/specs/2026-07-24-kdgame-boot-menu-milestone-design.md.
#![forbid(unsafe_code)]

pub mod core;
pub mod level;
pub mod logic;
pub mod model;
pub mod shell;

/// Process entry: parse argv, load config, guard single-instance, run the boot→menu flow.
/// Returns a process exit code.
pub fn run() -> i32 {
    shell::app::run()
}
