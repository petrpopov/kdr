//! Game-data paths and deterministic overlay lookup used by the shell and level loader.
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The shipped game-data layout under a ParadiseCrackedRemaster installation.
pub struct Assets {
    pub base: PathBuf,
    index: HashMap<String, PathBuf>,
    missing_texture_diagnostics: Mutex<BTreeSet<String>>,
}

impl Assets {
    /// Builds one deterministic, case-insensitive index of the unpacked overlays.
    ///
    /// Later overlays never replace a path supplied by an earlier one. Symlinks are
    /// deliberately excluded so an unpacked fixture cannot cause the VFS to escape
    /// an overlay root or recurse through a cycle.
    pub fn new(base: PathBuf) -> Self {
        let mut index = HashMap::new();
        for root in overlay_roots(&base) {
            index_root(&root, &mut index);
        }
        Self {
            base,
            index,
            missing_texture_diagnostics: Mutex::new(BTreeSet::new()),
        }
    }

    fn scripts(&self) -> PathBuf {
        self.pack_root().join("Scripts")
    }

    fn pack_root(&self) -> PathBuf {
        self.base.join("Data_unpacked/kdr_scripts")
    }

    /// `interface/<Name>.txt` screen definition.
    pub fn screen_file(&self, name: &str) -> PathBuf {
        self.scripts().join("interface").join(format!("{name}.txt"))
    }

    /// Resolves a menu asset through the same indexed overlays as level assets.
    /// The old base-relative fallback remains for callers that intentionally pass a
    /// not-yet-existing output path.
    pub fn asset(&self, rel: &str) -> PathBuf {
        self.index
            .get(&normalize_logical(rel))
            .cloned()
            .unwrap_or_else(|| self.base.join(rel))
    }

    /// Logical boot-film name → offline-transcoded H.264 stream beside the original Bink.
    pub fn film(&self, name: &str) -> PathBuf {
        self.base.join("Video").join(format!("{name}.h264"))
    }

    /// Menu-widget `.bik` reference → its offline-transcoded `.h264` sibling.
    pub fn clip(&self, rel: &str) -> PathBuf {
        let h264 = rel
            .strip_suffix(".bik")
            .or_else(|| rel.strip_suffix(".BIK"))
            .unwrap_or(rel)
            .to_owned()
            + ".h264";
        self.asset(&h264)
    }

    pub(crate) fn indexed_path(&self, logical: &str) -> Option<PathBuf> {
        self.index.get(&normalize_logical(logical)).cloned()
    }

    pub(crate) fn note_missing_texture(&self, logical: String) {
        // Poisoning only means a previous reporting caller panicked; retaining the
        // diagnostic is more useful than turning a missing texture into a panic.
        match self.missing_texture_diagnostics.lock() {
            Ok(mut diagnostics) => {
                diagnostics.insert(logical);
            }
            Err(poisoned) => {
                poisoned.into_inner().insert(logical);
            }
        }
    }

    /// Takes normalized missing-texture logical paths in stable lexicographic order.
    pub fn drain_missing_texture_diagnostics(&self) -> Vec<String> {
        let mut diagnostics = match self.missing_texture_diagnostics.lock() {
            Ok(diagnostics) => diagnostics,
            Err(poisoned) => poisoned.into_inner(),
        };
        std::mem::take(&mut *diagnostics).into_iter().collect()
    }
}

fn overlay_roots(base: &Path) -> [PathBuf; 8] {
    let unpacked = base.join("Data_unpacked");
    [
        unpacked.join("kdr_scripts"),
        unpacked.join("kdr_maps"),
        unpacked.join("kdr_textures"),
        unpacked.join("kdr_pictures"),
        unpacked.join("kdr_sounds_new"),
        unpacked.join("kdr_sounds"),
        unpacked.join("datavz"),
        base.to_path_buf(),
    ]
}

fn index_root(root: &Path, index: &mut HashMap<String, PathBuf>) {
    if !matches!(
        fs::symlink_metadata(root),
        Ok(metadata) if metadata.file_type().is_dir() && !metadata.file_type().is_symlink()
    ) {
        return;
    }
    index_directory(root, root, index);
}

fn index_directory(root: &Path, directory: &Path, index: &mut HashMap<String, PathBuf>) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    let mut entries: Vec<_> = entries.filter_map(Result::ok).collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_symlink() {
            continue;
        }
        let path = entry.path();
        if file_type.is_dir() {
            index_directory(root, &path, index);
        } else if file_type.is_file() {
            let Ok(relative) = path.strip_prefix(root) else {
                continue;
            };
            let Some(relative) = relative.to_str() else {
                continue;
            };
            index.entry(normalize_logical(relative)).or_insert(path);
        }
    }
}

/// Converts the Windows archive spelling to an overlay key.
pub(crate) fn normalize_logical(logical: &str) -> String {
    let path = logical.replace('\\', "/");
    let path = path.trim_start_matches('/');
    let path = path.strip_prefix("./").unwrap_or(path);
    path.split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect::<Vec<_>>()
        .join("/")
        .to_ascii_lowercase()
}
