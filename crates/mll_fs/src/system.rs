//! `system` — the top-level VFS. Mounts a set of sub-filesystems and resolves a path to the
//! one that owns it. The original is a global singleton with an internal directory tree; we
//! model it as an owned value with a flat mount list (later mounts shadow earlier ones for the
//! same path). The observable behavior — resolve / read / query / iterate — is identical.
use crate::error::{FsError, FsResult};
use crate::file_id::FileId;
use crate::fs_path::FsPath;
use crate::sub_fs::SubFs;
use std::collections::HashSet;
use std::sync::Arc;

#[derive(Default, Clone)]
pub struct System {
    mounts: Vec<Arc<dyn SubFs>>,
}

impl System {
    pub fn new() -> Self {
        Self::default()
    }

    /// Mount a sub-filesystem. Later mounts shadow earlier ones for the same path.
    pub fn mount(&mut self, fs: Arc<dyn SubFs>) {
        self.mounts.push(fs);
    }

    pub fn file_exists(&self, path: &FsPath) -> bool {
        self.mounts.iter().any(|fs| fs.file_exists(path))
    }

    pub fn read(&self, path: &FsPath) -> FsResult<Vec<u8>> {
        for fs in self.mounts.iter().rev() {
            if fs.file_exists(path) {
                return fs.read(path);
            }
        }
        Err(FsError::SystemNotFound {
            path: path.to_str().to_string(),
        })
    }

    pub fn file_size(&self, path: &FsPath) -> Option<u64> {
        self.mounts.iter().rev().find_map(|fs| fs.file_size(path))
    }

    pub fn is_dir(&self, path: &FsPath) -> bool {
        self.mounts.iter().any(|fs| fs.is_dir(path))
    }

    /// Directory listing merged across mounts (later mounts take precedence; deduped).
    pub fn list(&self, dir: &FsPath) -> Vec<String> {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for fs in self.mounts.iter().rev() {
            for name in fs.list(dir) {
                if seen.insert(name.clone()) {
                    out.push(name);
                }
            }
        }
        out
    }

    /// file_id iterator over a directory (== `new_iterator` + `get_id` at the system level):
    /// each immediate child, backed by its owning mount.
    pub fn iter(&self, dir: &FsPath) -> Vec<FileId> {
        let base = dir.to_str();
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for fs in self.mounts.iter().rev() {
            for name in fs.list(dir) {
                if !seen.insert(name.clone()) {
                    continue;
                }
                let child = if base.is_empty() {
                    name.clone()
                } else {
                    format!("{base}/{name}")
                };
                out.push(FileId::new(Arc::clone(fs), FsPath::new(&child)));
            }
        }
        out
    }
}
