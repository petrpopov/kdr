//! `hdd_sub_fs` — a plain disk filesystem mounted at a root directory. Reproduces the
//! original: the root is lowercased + `\`->`/` + trailing `/`; a virtual `fs_path` is
//! `translate`d to `root + path` on the real disk, then standard file ops run on it.
use crate::fs_path::FsPath;
use crate::sub_fs::SubFs;
use std::fs;
use std::io::Write;
use std::time::UNIX_EPOCH;

pub struct HddSubFs {
    root: String, // normalized, always ends with '/'
}

impl HddSubFs {
    pub fn new(root: &str) -> Self {
        let mut r = String::with_capacity(root.len() + 1);
        for c in root.chars() {
            r.push(if c == '\\' {
                '/'
            } else {
                c.to_ascii_lowercase()
            });
        }
        if !r.ends_with('/') {
            r.push('/');
        }
        HddSubFs { root: r }
    }

    fn translate(&self, path: &FsPath) -> String {
        format!("{}{}", self.root, path.to_str())
    }
}

impl SubFs for HddSubFs {
    fn file_exists(&self, path: &FsPath) -> bool {
        // The empty (root) path is "not found" in the original — matches the direct-call oracle
        // and avoids `translate("")` resolving to the existing root directory.
        !path.is_empty() && std::path::Path::new(&self.translate(path)).exists()
    }
    fn file_size(&self, path: &FsPath) -> Option<u64> {
        if path.is_empty() {
            return None;
        }
        fs::metadata(self.translate(path))
            .ok()
            .filter(|m| m.is_file())
            .map(|m| m.len())
    }
    fn is_dir(&self, path: &FsPath) -> bool {
        !path.is_empty()
            && fs::metadata(self.translate(path))
                .map(|m| m.is_dir())
                .unwrap_or(false)
    }
    fn is_readonly(&self, path: &FsPath) -> bool {
        fs::metadata(self.translate(path))
            .map(|m| m.permissions().readonly())
            .unwrap_or(false)
    }
    fn date(&self, path: &FsPath) -> i64 {
        if path.is_empty() {
            return 0;
        }
        fs::metadata(self.translate(path))
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0)
    }
    fn read(&self, path: &FsPath) -> Result<Vec<u8>, String> {
        fs::read(self.translate(path))
            .map_err(|e| format!("fs: can't create input file stream: {e}"))
    }
    fn write(&self, path: &FsPath, append: bool) -> Result<Box<dyn Write>, String> {
        let mut opts = fs::OpenOptions::new();
        opts.write(true).create(true);
        if append {
            opts.append(true);
        } else {
            opts.truncate(true);
        }
        opts.open(self.translate(path))
            .map(|f| Box::new(f) as Box<dyn Write>)
            .map_err(|e| format!("fs: can't create output file stream: {e}"))
    }
    fn make_dir(&self, path: &FsPath) -> Result<(), String> {
        fs::create_dir_all(self.translate(path)).map_err(|e| e.to_string())
    }
    fn delete_file(&self, path: &FsPath) -> Result<(), String> {
        fs::remove_file(self.translate(path)).map_err(|e| e.to_string())
    }
    fn list(&self, dir: &FsPath) -> Vec<String> {
        let mut out = Vec::new();
        if let Ok(rd) = fs::read_dir(self.translate(dir)) {
            for e in rd.flatten() {
                if let Ok(name) = e.file_name().into_string() {
                    if name != "." && name != ".." {
                        out.push(name);
                    }
                }
            }
        }
        out
    }
    fn disk_path(&self) -> String {
        self.root.clone()
    }
    fn system_readonly(&self) -> bool {
        false
    }
}
