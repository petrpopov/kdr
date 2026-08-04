//! Shared corpus-loading helper for `.grid` real-data gates.
//!
//! `logic_grid.rs` and `logic_hex.rs` each carry their own copy of this exact code (pre-existing,
//! from M5.1, not touched by this module to keep this change scoped to the file it was written
//! for). `logic_path.rs` uses this copy instead of adding a THIRD one — a future session doing
//! general cleanup can migrate the other two call sites onto this module without behaviour change.

use kdgame::logic::grid::Grid;
use std::path::PathBuf;

const DEFAULT_MODELS: &str =
    "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_maps/Models";

/// 31 grids ship for 32 maps: `suburbia_night` has a `.mllev` but no `.grid`, matching its
/// absence from `levels.txt`.
pub const SHIPPED_GRIDS: usize = 31;

pub fn models_dir() -> PathBuf {
    std::env::var_os("KDR_MODELS")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_MODELS))
}

pub fn grids() -> Vec<(String, Grid)> {
    let directory = models_dir();
    if !directory.is_dir() {
        eprintln!(
            "skip: KDR grid corpus unavailable ({})",
            directory.display()
        );
        return Vec::new();
    }
    let mut files: Vec<PathBuf> = std::fs::read_dir(&directory)
        .expect("read models dir")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("grid"))
        })
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|path| {
            let level = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or_default()
                .to_owned();
            let bytes = std::fs::read(&path).expect("read grid");
            let grid = Grid::parse(&level, &bytes)
                .unwrap_or_else(|error| panic!("{level}.grid must parse: {error}"));
            (level, grid)
        })
        .collect()
}
