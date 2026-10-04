//! `sub_fs` — the common interface every mounted sub-filesystem implements (mirrors the
//! original `mll::fs::sub_fs` base). `HddSubFs` (disk) and `PakReader` (`.pak`) implement it;
//! `System` mounts a set of them. Paths are `FsPath` (already normalized/lowercased).
use crate::error::FsResult;
use crate::fs_path::FsPath;
use std::io::Write;

pub trait SubFs: Send + Sync {
    fn file_exists(&self, path: &FsPath) -> bool;
    fn file_size(&self, path: &FsPath) -> Option<u64>;
    fn is_dir(&self, path: &FsPath) -> bool;
    fn is_readonly(&self, path: &FsPath) -> bool;
    /// Modification time as a unix timestamp (seconds); 0 if unknown.
    fn date(&self, path: &FsPath) -> i64;
    /// Read a file's bytes (== `r_open_file` then slurp the stream).
    fn read(&self, path: &FsPath) -> FsResult<Vec<u8>>;
    /// Open a file for writing (== `w_open_file`). A read-only fs (a `.pak`) returns an error.
    fn write(&self, path: &FsPath, append: bool) -> FsResult<Box<dyn Write>>;
    fn make_dir(&self, path: &FsPath) -> FsResult<()>;
    fn delete_file(&self, path: &FsPath) -> FsResult<()>;
    /// Immediate child names of a directory (== `new_iterator`). Order is fs-defined:
    /// central-directory order for a `.pak`, OS readdir order for disk. Excludes `.`/`..`.
    fn list(&self, dir: &FsPath) -> Vec<String>;
    /// The physical location backing this fs (mount root for disk; archive path for a pak).
    fn disk_path(&self) -> String;
    /// Whether this fs rejects writes (a `.pak` is read-only).
    fn system_readonly(&self) -> bool;
}
