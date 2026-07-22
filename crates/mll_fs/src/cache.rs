//! `cache` — a file_id cache keyed by path. The original is a hash-bucket structure; the
//! externally observable behavior is a map keyed by the file's path (see `recon/RECON.md`).
use crate::file_id::FileId;
use std::collections::HashMap;

#[derive(Default)]
pub struct Cache {
    map: HashMap<String, FileId>,
}

impl Cache {
    pub fn new() -> Self {
        Self::default()
    }
    /// Store (memoize) a file_id under its path. == `add_single_query`.
    pub fn add_single_query(&mut self, id: FileId) {
        self.map.insert(id.path(), id);
    }
    /// Return the cached file_id for a path, or None on a miss. == `single_query_stored`.
    pub fn single_query_stored(&self, path: &str) -> Option<FileId> {
        self.map.get(path).cloned()
    }
    /// Forget a cached file_id. == `drop_file`.
    pub fn drop_file(&mut self, id: &FileId) {
        self.map.remove(&id.path());
    }
    /// Clear the whole cache. == `clear_all`.
    pub fn clear_all(&mut self) {
        self.map.clear();
    }
    pub fn len(&self) -> usize {
        self.map.len()
    }
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fs_path::FsPath;
    #[test]
    fn memoize() {
        let mut c = Cache::new();
        assert!(c.single_query_stored("scripts/a.act").is_none());
        let id = FileId::from_path(FsPath::new("Scripts/a.act"));
        c.add_single_query(id.clone());
        assert_eq!(
            c.single_query_stored("scripts/a.act").unwrap().name(),
            "a.act"
        );
        assert_eq!(c.len(), 1);
        c.drop_file(&id);
        assert!(c.single_query_stored("scripts/a.act").is_none());
        c.add_single_query(FileId::from_path(FsPath::new("b")));
        c.clear_all();
        assert!(c.is_empty());
    }
}
