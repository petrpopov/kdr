//! `fs_guider` — a stateful walker over a directory's entries in the mounted `System`
//! (mirrors the original's `is_done`/`next`/`item` navigation). The original walks an internal
//! directory tree via `system::instance()`; we enumerate the resolved children functionally.
use crate::file_id::FileId;
use crate::fs_path::FsPath;
use crate::system::System;

pub struct FsGuider {
    items: Vec<FileId>,
    pos: usize,
}

impl FsGuider {
    /// Start walking the entries directly under `dir` across the system's mounts.
    pub fn new(system: &System, dir: &FsPath) -> Self {
        FsGuider {
            items: system.iter(dir),
            pos: 0,
        }
    }

    pub fn is_done(&self) -> bool {
        self.pos >= self.items.len()
    }
    /// The current entry (None once done). == `item`.
    pub fn item(&self) -> Option<&FileId> {
        self.items.get(self.pos)
    }
    /// Advance to the next entry. == `next`.
    pub fn next(&mut self) {
        if self.pos < self.items.len() {
            self.pos += 1;
        }
    }
    pub fn reset(&mut self) {
        self.pos = 0;
    }
    pub fn len(&self) -> usize {
        self.items.len()
    }
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}
