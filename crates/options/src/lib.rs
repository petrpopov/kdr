//! `options` — Rust reimplementation of `Options.exe`'s platform-free settings core.
//!
//! `Options.exe` is the small GUI utility from Paradise Cracked Remaster (video / control /
//! game / modifications tabs) that reads and writes `system.cfg` and launches the game. This crate
//! is a 1:1 port of the *core* logic already reconstructed in C++ at
//! `Options/faithful/src/core/` (`config.{hpp,cpp}`, `mod_scan.{hpp,cpp}`,
//! `video_modes.{hpp,cpp}`) — step 1 of "no more C++ in the project" (owner directive,
//! 2026-08-13). The C++ reconstruction is **not removed**: it stays the reference oracle until
//! step 2 (the dialog UI) also lands in Rust, at which point `Options/faithful/` retires.
//!
//! Ported modules:
//! - [`config`] — the 34-key settings store ([`Config`]): defaults, `system.cfg` load/save.
//! - [`mod_scan`] — scans `<base>/Mods/*/info.txt` (CP1251) into UTF-8 [`mod_scan::ModInfo`].
//! - [`video_modes`] — plain-data [`video_modes::VideoMode`] sort/dedupe (no OS enumeration;
//!   that lives in the platform layer, not ported here).
//!
//! # This is NOT `crates/kdgame`'s settings registry
//!
//! `crates/kdgame/src/core/config.rs` implements a **different program's** settings registry:
//! the main game's 56-key `sub_4908A0` table (`kdgame.exe`), with its own single
//! lexicographic-stream writer. `Options.exe`'s 34 keys are a strict *subset* of that table by
//! name, but **eight of the keys the two programs share have different defaults** —
//! `system.video.bpp` (16 vs 32), `system.video.freq` (85 vs 0), `system.video.gamma` (1.0 vs
//! 0.8), `system.video.usecompressing` / `tl_optimization` (0 vs 1), `system.net.refreshtime`
//! (10.0 vs 3.0), `game.anispeed` (3.0 vs 1.5), `game.camera_speed` (1.0 vs 1.5) — and the file
//! writer groups keys by type (int, then float, then string) rather than in one lexicographic
//! pass. See `docs/audit/recon-options-exe-keys.md` for the disassembly evidence. Do not merge
//! these two modules, and do not reuse one program's default table for the other: that would
//! silently corrupt whichever program's `system.cfg`.
#![forbid(unsafe_code)]

pub mod config;
pub mod mod_scan;
pub mod video_modes;

pub use config::Config;
pub use mod_scan::{scan_mods, ModInfo};
pub use video_modes::{dedupe_sort_modes, VideoMode};
