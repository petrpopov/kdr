//! `file_id` — an identity/metadata handle: a `(sub_fs, fs_path)` pair. The string accessors
//! (`path`/`name`/`fname`/`ext`/`dir`) are pure functions of the normalized path (from the
//! original `file_id::*`, see `recon/RECON.md`); the rest delegate to the held sub-fs.
use crate::fs_path::FsPath;
use crate::sub_fs::SubFs;
use std::sync::Arc;

#[derive(Clone)]
pub struct FileId {
    fs: Option<Arc<dyn SubFs>>,
    path: FsPath,
}

impl FileId {
    pub fn new(fs: Arc<dyn SubFs>, path: FsPath) -> Self {
        FileId { fs: Some(fs), path }
    }
    /// A path-only file_id (string accessors work; the delegating queries return defaults).
    pub fn from_path(path: FsPath) -> Self {
        FileId { fs: None, path }
    }

    pub fn fs_path(&self) -> &FsPath {
        &self.path
    }
    pub fn sub_fs(&self) -> Option<&Arc<dyn SubFs>> {
        self.fs.as_ref()
    }

    /// Full normalized path.
    pub fn path(&self) -> String {
        self.path.to_str()
    }
    /// Filename: the substring after the last `/`.
    pub fn name(&self) -> String {
        let s = self.path.to_str();
        match s.rfind('/') {
            Some(i) => s[i + 1..].to_string(),
            None => s,
        }
    }
    /// Filename without extension: `name` up to the FIRST `.` (so `a.b.c` -> `a`).
    pub fn fname(&self) -> String {
        let name = self.name();
        match name.find('.') {
            Some(j) => name[..j].to_string(),
            None => name,
        }
    }
    /// Extension: `name` after the FIRST `.` (so `a.b.c` -> `b.c`); empty if no dot.
    pub fn ext(&self) -> String {
        let name = self.name();
        match name.find('.') {
            Some(j) => name[j + 1..].to_string(),
            None => String::new(),
        }
    }
    /// Directory: the substring up to and including the last `/` (empty if none).
    pub fn dir(&self) -> String {
        let s = self.path.to_str();
        match s.rfind('/') {
            Some(i) => s[..=i].to_string(),
            None => String::new(),
        }
    }

    pub fn file_size(&self) -> Option<u64> {
        self.fs.as_ref()?.file_size(&self.path)
    }
    pub fn is_dir(&self) -> bool {
        self.fs.as_ref().is_some_and(|f| f.is_dir(&self.path))
    }
    pub fn is_readonly(&self) -> bool {
        self.fs.as_ref().is_some_and(|f| f.is_readonly(&self.path))
    }
    pub fn date(&self) -> i64 {
        self.fs.as_ref().map_or(0, |f| f.date(&self.path))
    }
    pub fn disk_path(&self) -> String {
        self.fs.as_ref().map_or_else(String::new, |f| f.disk_path())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn id(p: &str) -> FileId {
        FileId::from_path(FsPath::new(p))
    }
    #[test]
    fn string_accessors() {
        let f = id("Scripts/Acts/ann.act");
        assert_eq!(f.path(), "scripts/acts/ann.act");
        assert_eq!(f.name(), "ann.act");
        assert_eq!(f.fname(), "ann");
        assert_eq!(f.ext(), "act");
        assert_eq!(f.dir(), "scripts/acts/");
        // first-dot split
        let g = id("a.b.c");
        assert_eq!(g.name(), "a.b.c");
        assert_eq!(g.fname(), "a");
        assert_eq!(g.ext(), "b.c");
        // no extension / no dir
        let h = id("readme");
        assert_eq!(h.name(), "readme");
        assert_eq!(h.fname(), "readme");
        assert_eq!(h.ext(), "");
        assert_eq!(h.dir(), "");
    }
}
