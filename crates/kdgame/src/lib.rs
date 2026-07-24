//! kdgame — the KDR/ВЗ:ПИ 1.64 engine host, ported cross-platform.
//! Milestone 1: boot → intro films → main menu. See
//! docs/superpowers/specs/2026-07-24-kdgame-boot-menu-milestone-design.md.

pub mod core;
pub mod shell;

/// Process entry: parse argv, load config, guard single-instance, run the boot→menu flow.
/// Returns a process exit code. (Populated in Phase 7; a stub for now so the crate builds.)
pub fn run() -> i32 {
    0
}
