//! Game-data paths and deterministic overlay lookup used by the shell and level loader.
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The shipped game-data layout under a ParadiseCrackedRemaster installation.
pub struct Assets {
    pub base: PathBuf,
    index: HashMap<String, PathBuf>,
    missing_texture_diagnostics: Mutex<BTreeSet<String>>,
    texture_fallback_diagnostics: Mutex<BTreeMap<String, String>>,
}

/// Alternate texture extensions tried, in priority order, when the exact logical path a
/// shader asks for is not in the index. The shader text names the material's original
/// authoring format; the shipped overlay sometimes only has a re-exported/re-compressed
/// sibling under a different extension in the same directory (see
/// `docs/superpowers/plans/2026-07-28-kdgame-m2.3-dds-and-texture-fallback.md`).
const TEXTURE_FALLBACK_EXTENSIONS: [&str; 6] = ["tga", "dds", "jpg", "jpeg", "bmp", "pcx"];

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
            texture_fallback_diagnostics: Mutex::new(BTreeMap::new()),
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

    /// Resolves a texture reference against the index, applying the ordered fallback rule
    /// (first hit wins) when the exact logical path is not shipped:
    ///
    /// 1. exact normalized path;
    /// 2. same stem, alternate extension, tried in [`TEXTURE_FALLBACK_EXTENSIONS`] order
    ///    (skipping the extension already tried);
    /// 3. same stem + extension resolved case-insensitively anywhere in the index — this is
    ///    already subsumed by (1)/(2), because [`normalize_logical`] lower-cases every index
    ///    key *and* every lookup, so the index is inherently case-insensitive.
    ///
    /// `logical` must already be [`normalize_logical`]-normalized (callers hold the original,
    /// pre-fallback logical path for diagnostics). Returns the resolved path and, when a
    /// fallback rule fired, the substitute logical path actually found on disk.
    pub(crate) fn resolve_texture_path(&self, logical: &str) -> Option<(PathBuf, Option<String>)> {
        if let Some(path) = self.indexed_path(logical) {
            return Some((path, None));
        }
        let (stem, original_extension) = split_stem_extension(logical);
        for extension in TEXTURE_FALLBACK_EXTENSIONS {
            if original_extension == Some(extension) {
                continue;
            }
            let candidate = format!("{stem}.{extension}");
            if let Some(path) = self.indexed_path(&candidate) {
                self.note_texture_fallback(logical.to_owned(), candidate.clone());
                return Some((path, Some(candidate)));
            }
        }
        None
    }

    fn note_texture_fallback(&self, logical: String, resolved: String) {
        match self.texture_fallback_diagnostics.lock() {
            Ok(mut diagnostics) => {
                diagnostics.insert(logical, resolved);
            }
            Err(poisoned) => {
                poisoned.into_inner().insert(logical, resolved);
            }
        }
    }

    /// Takes recorded (logical, resolved-fallback-path) pairs in stable lexicographic order,
    /// so a texture-extension fallback firing is auditable rather than silent. Destructive:
    /// prefer this for a one-shot, whole-session/whole-corpus total (e.g. a test asserting the
    /// grand total across every level it loads).
    pub fn drain_texture_fallback_diagnostics(&self) -> Vec<(String, String)> {
        let mut diagnostics = match self.texture_fallback_diagnostics.lock() {
            Ok(diagnostics) => diagnostics,
            Err(poisoned) => poisoned.into_inner(),
        };
        std::mem::take(&mut *diagnostics).into_iter().collect()
    }

    /// Non-destructive snapshot of the same (logical, resolved-fallback-path) pairs, in the
    /// same stable order. A single game session visits many levels sharing one `Assets`, so a
    /// per-level reporting site (see `GameScene::load_from_bytes_with_trace`) must not clear the
    /// record before a later, whole-run consumer (e.g. a corpus test) gets a chance to read it.
    pub fn texture_fallback_diagnostics(&self) -> Vec<(String, String)> {
        match self.texture_fallback_diagnostics.lock() {
            Ok(diagnostics) => diagnostics.clone().into_iter().collect(),
            Err(poisoned) => poisoned.into_inner().clone().into_iter().collect(),
        }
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

fn overlay_roots(base: &Path) -> [PathBuf; 9] {
    let unpacked = base.join("Data_unpacked");
    [
        unpacked.join("kdr_scripts"),
        unpacked.join("kdr_maps"),
        unpacked.join("kdr_textures"),
        unpacked.join("kdr_pictures"),
        unpacked.join("kdr_sounds_new"),
        unpacked.join("kdr_sounds"),
        // M4.5: character `.SKIN`/`.SKEL` data (`Animations/Skins/**`, `Animations/Anims/**`) --
        // added alongside the other overlays because nothing indexed it before, and `Assets` is
        // the only path this port's production code reads game data through (as opposed to the
        // model-layer tests under `tests/`, which read the shipped tree directly by path and so
        // never needed this overlay listed here at all). Ordered before `datavz`, which ships an
        // older overlapping `Animations/**` subtree of its own, on the same "primary overlay wins"
        // precedent `kdr_scripts` already sets for `Scripts/**` -- measured: the two overlays'
        // `Animations/**` trees do not actually collide on any path this milestone reads
        // (`hacker_base.SKIN`/`armyuser.txt`/`f_st_lazy_02.SKEL` each exist under exactly one of
        // the two), so this ordering is precautionary rather than fixing an observed conflict.
        unpacked.join("kdr_animations"),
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

/// Splits a normalized logical path into `(stem, extension)`, where `stem` keeps its
/// directory prefix and trailing dot-less name, and `extension` is the final filename's
/// suffix after the last `.` (lower-case already, since the input is normalized). Returns
/// `None` for the extension when the filename has no dot.
fn split_stem_extension(logical: &str) -> (&str, Option<&str>) {
    let file_start = logical.rfind('/').map_or(0, |index| index + 1);
    let file_name = &logical[file_start..];
    match file_name.rfind('.') {
        Some(dot) => (&logical[..file_start + dot], Some(&file_name[dot + 1..])),
        None => (logical, None),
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
