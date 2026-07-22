//! `mll_core` — the KDR engine foundation layer (MiST Land Library core).
//!
//! Faithful port of the determinate pieces (`utils::time`/`timer`, `utils::named_vars`,
//! `io::printf` and the string/token manipulators) plus an idiomatic reimplementation of the
//! `debug` log/crash/report service. See `recon/RECON.md` and `oracle/KNOWN_DIVERGENCES.md`.
#![forbid(unsafe_code)]

pub mod io;
pub mod log;
pub mod named_vars;
pub mod printf;
pub mod report;
pub mod text;
pub mod time;
