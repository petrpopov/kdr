//! Game-data source: the engine VFS over the shipped `.pak` set with the original's own
//! mount priorities, plus a working-directory disk overlay on top.
//!
//! The original's filesystem (compiled into kdgame.exe — kdgame does not import mll_fs.dll)
//! resolves a logical name by priority: a plain file under the working directory wins, then
//! the pack set by ascending mount priority — `mods/<game.mod>/*.pak` (0) shadows
//! `polmis/*.pak` (1), which shadows `Data/*.pak` (2) — with names compared lower-case. The
//! port mounts the same order through [`mll_fs::System`] (later mounts shadow earlier ones):
//! `Data` paks first, then `polmis`, then the mod's, and the disk overlay ([`mll_fs::HddSubFs`])
//! last, so disk beats every pack exactly as in the original.
//!
//! ⚠️ `Data_unpacked/` is NOT a source. It is a remaster-era development convenience (a
//! byte-extract of the packs; the one known divergence is `Scripts/levels.txt`, which the
//! unpacked tree carries with a developer `h_sandbox` row the packs do not have). Everything
//! the port reads now comes out of the packs or off the working-directory disk.
//!
//! Two read shapes live side by side:
//! * byte reads ([`Assets::read_bytes`], [`Assets::file_source`], [`Assets::sound_scripts`])
//!   go straight to the VFS — pack bytes are decrypted/inflated in memory and never touch the
//!   disk;
//! * the older path-shaped API ([`Assets::asset`], [`Assets::screen_file`], …) materializes a
//!   pack entry into a cache directory under the game root on first use and hands out that
//!   path, so the port's hundreds of path-based readers keep working unchanged while their
//!   bytes still come from the packs. The cache is content-stable (extract-if-missing); it is
//!   a port artifact, see `oracle/KNOWN_DIVERGENCES.md`.
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// The pack password, one for all eight shipped archives. In the original it is baked into
/// kdgame.exe (the remaster's only code change — the 64-byte password patch); the install
/// also carries it verbatim in `Data/password.txt` `[ДАН]`.
pub(crate) const PAK_PASSWORD: &str = "[removed]*******************";

/// Where materialized pack entries live under the game root. A dot-directory beside the
/// engine's own `logs/`/`saves/` — never indexed, never listed.
const CACHE_DIR_NAME: &str = ".kdr_vfs_cache";

/// The remaster's dev extract of the packs. Not a source of the original's VFS (it does not
/// exist in a stock install), and deliberately not one here either.
const UNPACKED_DIR_NAME: &str = "Data_unpacked";

/// The shipped game-data layout under a ParadiseCrackedRemaster installation.
pub struct Assets {
    pub base: PathBuf,
    /// The mounted VFS: `Data` paks < `polmis` paks < mod paks < disk overlay at `base`
    /// (mounts shadow in order, so the LAST mount — disk — wins, as in the original).
    system: mll_fs::System,
    /// Every resolvable logical name and where it lives. Keys are [`normalize_logical`]-spelled.
    index: HashMap<String, Source>,
    /// Root for materialized pack entries (see the module doc).
    cache_dir: PathBuf,
    missing_texture_diagnostics: Mutex<BTreeSet<String>>,
    texture_fallback_diagnostics: Mutex<BTreeMap<String, String>>,
}

/// Where a logical name resolves to: a real file on disk (overlay or working directory), or
/// an entry inside the mounted pack set.
#[derive(Clone)]
enum Source {
    Disk(PathBuf),
    Vfs,
}

/// Alternate texture extensions tried, in priority order, when the exact logical path a
/// shader asks for is not in the index. The shader text names the material's original
/// authoring format; the shipped overlay sometimes only has a re-exported/re-compressed
/// sibling under a different extension in the same directory (see
/// `docs/superpowers/plans/2026-07-28-kdgame-m2.3-dds-and-texture-fallback.md`).
const TEXTURE_FALLBACK_EXTENSIONS: [&str; 6] = ["tga", "dds", "jpg", "jpeg", "bmp", "pcx"];

impl Assets {
    /// Builds the VFS the same way the original boots it: the active mod comes from the
    /// engine config's `game.mod` key (empty = no mod), and the pack directories are mounted
    /// in the original's priority order with the working-directory disk overlay on top.
    pub fn new(base: PathBuf) -> Self {
        let game_mod = crate::core::config::SystemConfig::load()
            .text("game.mod")
            .trim()
            .to_owned();
        Self::with_mod(base, &game_mod)
    }

    /// [`Assets::new`] with the mod name supplied by the caller (tests pin it instead of
    /// reading the machine's config).
    #[must_use]
    pub fn with_mod(base: PathBuf, game_mod: &str) -> Self {
        let mut system = mll_fs::System::new();
        let mut index = HashMap::new();
        // Packs in ASCENDING priority — later insertions into the index (and later mounts)
        // win, so mods shadow polmis, polmis shadows Data.
        for dir in pack_dirs(&base, game_mod) {
            for pak_path in paks_in(&dir) {
                let Some(pak_path_str) = pak_path.to_str() else {
                    continue;
                };
                match mll_fs::PakReader::open_lazy(pak_path_str, PAK_PASSWORD) {
                    Ok(pak) => {
                        for entry in pak.entries() {
                            if entry.is_dir() {
                                continue;
                            }
                            index.insert(normalize_logical(&entry.name), Source::Vfs);
                        }
                        system.mount(Arc::new(pak));
                    }
                    Err(error) => {
                        eprintln!(
                            "kdr assets: cannot mount {} ({error}) -- its files are \
                             unreachable through the VFS",
                            pak_path.display()
                        );
                    }
                }
            }
        }
        // The disk overlay LAST: a plain working-directory file beats every pack, as in the
        // original. Symlinks stay excluded so an unpacked fixture cannot escape the root.
        walk_disk_root(&base, &base, &mut index);
        if let Some(base_str) = base.to_str() {
            system.mount(Arc::new(mll_fs::HddSubFs::new(base_str)));
        }
        let cache_dir = cache_root_for(&base);
        Self {
            base,
            system,
            index,
            cache_dir,
            missing_texture_diagnostics: Mutex::new(BTreeSet::new()),
            texture_fallback_diagnostics: Mutex::new(BTreeMap::new()),
        }
    }

    /// Byte read by logical path — the VFS read, no materialization. Resolves exactly the way
    /// the original's filesystem answers an open: the working-directory disk is asked FIRST
    /// (dynamically — a file dropped next to the game is seen without a reboot), then the pack
    /// set by mount priority.
    pub fn read_bytes(&self, logical: &str) -> Option<Vec<u8>> {
        self.system
            .read(&mll_fs::FsPath::new(&normalize_logical(logical)))
            .ok()
    }

    /// Materializes a pack entry into the cache directory and returns its path. Idempotent
    /// and benign under concurrency (write beside + rename); returns `None` only when the
    /// entry cannot be read at all.
    fn materialize(&self, normalized: &str) -> Option<PathBuf> {
        let target = self.cache_dir.join(normalized);
        if target.is_file() {
            return Some(target);
        }
        let bytes = self.system.read(&mll_fs::FsPath::new(normalized)).ok()?;
        let parent = target.parent()?;
        fs::create_dir_all(parent).ok()?;
        let staging = target.with_file_name(format!(
            "{}.part-{}",
            target.file_name()?.to_string_lossy(),
            std::process::id()
        ));
        if fs::write(&staging, &bytes).is_err() {
            let _ = fs::remove_file(&staging);
            return None;
        }
        // A concurrent extractor may have won the race; either way the target now exists.
        if fs::rename(&staging, &target).is_err() {
            let _ = fs::remove_file(&staging);
            if !target.is_file() {
                return None;
            }
        }
        Some(target)
    }

    /// `scripts/interface/<Name>.txt` screen definition — the path `sub_48A730` builds out of the
    /// factory's own `"scripts/interface/"` prefix and `".txt"` suffix.
    ///
    /// Resolved through the VFS index, not by joining a directory directly: ten of the
    /// engine's screens are shipped ONLY in the `datavz` pack — `PanicScreen.txt` among them,
    /// under a capital-`I` `Scripts/Interface/` at that — and a direct join could not see any of
    /// them. `HANDOFF.md` had `FormMgr::enter_panic` blocked on "`PanicScreen.txt` is not in the
    /// KDR packs"; it is, and this join was the reason it looked as though it was not.
    pub fn screen_file(&self, name: &str) -> PathBuf {
        let normalized = normalize_logical(&format!("Scripts/interface/{name}.txt"));
        match self.index.get(&normalized).cloned() {
            Some(source) => self.path_of(&normalized, source),
            // Not indexed (a not-yet-shipped name, or an `Assets` over a root that does not
            // exist): name the file where the WORKING DIRECTORY would put it — the same
            // working-directory-relative construction the original's screen factory uses.
            None => self.base.join(format!("scripts/interface/{name}.txt")),
        }
    }

    /// `fonts/<name>.mlf`, the path `FontMgr` builds.
    ///
    /// Both halves are literals in the manager's own constructor (`sub_4B89E0`, `0x4B89E0`, which
    /// stores `"fonts/"` at `this+40` and `".mlf"` at `this+44`) and `sub_4B9130` concatenates
    /// them around the caller's name. Resolved through the VFS index like every other asset,
    /// so a mod that ships its own font wins the same way it wins for a texture.
    pub fn font(&self, name: &str) -> PathBuf {
        self.asset(&format!("fonts/{name}.mlf"))
    }

    /// Resolves a menu asset through the same VFS as level assets.
    /// The old base-relative fallback remains for callers that intentionally pass a
    /// not-yet-existing output path.
    pub fn asset(&self, rel: &str) -> PathBuf {
        let normalized = normalize_logical(rel);
        match self.index.get(&normalized).cloned() {
            Some(source) => self.path_of(&normalized, source),
            None => self.base.join(rel),
        }
    }

    fn path_of(&self, normalized: &str, source: Source) -> PathBuf {
        match source {
            Source::Disk(path) => path,
            Source::Vfs => self
                .materialize(normalized)
                .unwrap_or_else(|| self.base.join(normalized)),
        }
    }

    /// Logical boot-film name → offline-transcoded H.264 stream beside the original Bink.
    pub fn film(&self, name: &str) -> PathBuf {
        self.base.join("Video").join(format!("{name}.h264"))
    }

    /// Boot-film logical name → the `.ogg` soundtrack the remaster ships beside the
    /// original Bink (`[ДАН]`: каждый `Video/*.bik` несёт аудиодорожку, ремастер положил
    /// `<имя>.ogg` рядом; `binks-kdr/*.bik` немые — их дорожек нет). Логический путь для
    /// `muffle::Sound::play_stream_once`, разрешается VFS-индексом.
    #[must_use]
    pub fn film_audio(&self, name: &str) -> String {
        format!("video/{name}.ogg")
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
        let normalized = normalize_logical(logical);
        match self.index.get(&normalized)?.clone() {
            Source::Disk(path) => Some(path),
            Source::Vfs => self.materialize(&normalized),
        }
    }

    /// The VFS as a `Send + Sync` file source for the audio engine.
    ///
    /// [`Assets`] itself is handed round as an `Rc` and so cannot cross the thread boundary
    /// `muffle::FileSource` requires (the decode thread reads through it). A clone of the
    /// mounted [`mll_fs::System`] shares the open pack handles, so sound resolution stays on
    /// exactly the same priority order — disk overlay first, then mod / polmis / `Data` packs —
    /// that every other asset uses, with bytes read straight out of the packs.
    #[must_use]
    pub fn file_source(&self) -> Arc<dyn muffle::FileSource> {
        Arc::new(VfsFiles {
            system: self.system.clone(),
        })
    }

    /// Every `.seng` sound script in the VFS, as `(logical path, text)`, in path order.
    ///
    /// The original does not name its sound scripts: `sub_4F21C0` walks a directory listing and
    /// takes every entry whose extension compares equal to `".seng"`. Reproduced here over the
    /// index, which is the port's directory listing — restricted to `Scripts/Sound/`, which is
    /// the directory the shipped scripts live in. Without the prefix the disk overlay (the
    /// working directory itself) would yield every script a SECOND time under its own
    /// subdirectory spelling, and the engine scans one directory, not a tree.
    #[must_use]
    pub fn sound_scripts(&self) -> Vec<(String, String)> {
        let mut logical: Vec<&String> = self
            .index
            .keys()
            .filter(|path| path.starts_with("scripts/sound/") && path.ends_with(".seng"))
            .collect();
        logical.sort_unstable();
        logical
            .into_iter()
            .filter_map(|path| {
                let bytes = self.read_bytes(path)?;
                Some((path.clone(), String::from_utf8_lossy(&bytes).into_owned()))
            })
            .collect()
    }

    /// ≙ `sub_4AB920` — перечисление ОДНОГО каталога по логическому пути.
    ///
    /// Оригинал перебирает каталог настоящим `FindFirstFile`; у порта каталог — это VFS-индекс,
    /// поэтому берутся ключи, лежащие НЕПОСРЕДСТВЕННО под `prefix` (вложенные подкаталоги
    /// не разворачиваются: движок читает один уровень, а не дерево).
    ///
    /// ⚠️ **Порядок — лексикографический, и это [ВЫВОД ПОРТА]**, а не измеренный порядок
    /// `FindFirstFile`. У `LoadingScreen` от порядка зависит наблюдаемое поведение: его розыгрыш
    /// картинки — `rand() % (n - 1)`, то есть ПОСЛЕДНИЙ элемент списка не выпадает никогда
    /// (`crate::shell::loading_screen::shipped_pick`). NTFS отдаёт имена в порядке своего
    /// B-дерева, то есть практически по алфавиту, так что сортировка даёт тот же ответ на
    /// шипнутых данных, — но детерминированность здесь наша, а не оригинала.
    #[must_use]
    pub fn list_directory(&self, prefix: &str) -> Vec<String> {
        let normalized = normalize_logical(prefix);
        if normalized.is_empty() {
            return Vec::new();
        }
        let prefix = format!("{normalized}/");
        let mut paths: Vec<String> = self
            .index
            .keys()
            .filter(|path| {
                path.strip_prefix(&prefix)
                    .is_some_and(|rest| !rest.is_empty() && !rest.contains('/'))
            })
            .cloned()
            .collect();
        paths.sort_unstable();
        paths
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

/// A snapshot of the VFS that reads bytes by logical path. See [`Assets::file_source`].
struct VfsFiles {
    system: mll_fs::System,
}

impl muffle::FileSource for VfsFiles {
    fn read(&self, vfs_path: &str) -> Option<Vec<u8>> {
        self.system
            .read(&mll_fs::FsPath::new(&normalize_logical(vfs_path)))
            .ok()
    }
}

/// The pack directories of `base` in ASCENDING mount priority: `Data`, then `polmis` (the
/// mission-pack overlay of the stock install), then the active mod's directory under `mods/`.
/// Missing directories simply contribute nothing. Case spellings follow the installs as
/// shipped: `Data`, `polmis`/`PoLmis`, `mods`/`Mods`.
fn pack_dirs(base: &Path, game_mod: &str) -> Vec<PathBuf> {
    let mut dirs = vec![base.join("Data")];
    for name in ["polmis", "PoLmis"] {
        let dir = base.join(name);
        if dir.is_dir() {
            dirs.push(dir);
            break;
        }
    }
    let mod_name = game_mod.trim();
    if !mod_name.is_empty() {
        for parent in ["mods", "Mods"] {
            let dir = base.join(parent).join(mod_name);
            if dir.is_dir() {
                dirs.push(dir);
                break;
            }
        }
    }
    dirs
}

/// The `*.pak` files of one pack directory, sorted by file name — deterministic across
/// machines and boots. (Two paks of ONE directory rarely ship the same name; the original's
/// rb-tree does not order same-priority mounts in any way the corpus could observe, so the
/// port picks file order and records it as its own choice.)
fn paks_in(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut paks: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("pak"))
        })
        .collect();
    paks.sort();
    paks
}

/// The materialization cache root: `<base>/.kdr_vfs_cache` when the game root is writable,
/// else a per-machine temp directory (a read-only install still gets a working VFS).
fn cache_root_for(base: &Path) -> PathBuf {
    let preferred = base.join(CACHE_DIR_NAME);
    if fs::create_dir_all(&preferred).is_ok() {
        return preferred;
    }
    let fallback = std::env::temp_dir().join("kdr-vfs-cache");
    let _ = fs::create_dir_all(&fallback);
    fallback
}

/// Indexes every real file under `root` (recursively) as a disk-resolved source, OVERWRITING
/// any pack resolution of the same logical name — the working-directory overlay wins.
///
/// Skipped: symlinks (an unpacked fixture must not escape the root or recurse through a
/// cycle), macOS copy artifacts (`._*`, `.DS_Store` — the original reads packs, not
/// directories, and never sees them), the dev-only `Data_unpacked` extract, and this port's
/// own materialization cache.
fn walk_disk_root(base: &Path, root: &Path, index: &mut HashMap<String, Source>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    let mut entries: Vec<_> = entries.filter_map(Result::ok).collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with("._") || name == ".DS_Store" {
            continue;
        }
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_symlink() {
            continue;
        }
        let path = entry.path();
        if file_type.is_dir() {
            // Neither a source of the original's VFS nor anything the engine should see.
            if root == base && (name == UNPACKED_DIR_NAME || name == CACHE_DIR_NAME) {
                continue;
            }
            walk_disk_root(base, &path, index);
        } else if file_type.is_file() {
            let Ok(relative) = path.strip_prefix(base) else {
                continue;
            };
            let Some(relative) = relative.to_str() else {
                continue;
            };
            index.insert(normalize_logical(relative), Source::Disk(path));
        }
    }
}

/// Splits a normalized logical path into `(stem, extension)`, where stem keeps its
/// directory prefix and trailing dot-less name, and extension is the final filename's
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

/// Converts the Windows archive spelling to a VFS key.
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

#[cfg(test)]
mod vfs_order_tests {
    use super::*;

    /// A minimal STORED (method 0, unencrypted) zip image, built by hand — the same layout
    /// `mll_fs` accepts from the shipped packs, without needing a writer dependency.
    fn stored_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        use std::io::Write as _;
        fn crc_of(data: &[u8]) -> u32 {
            mll_fs::crc32::crc32(data)
        }
        let mut out = Vec::new();
        let mut central = Vec::new();
        let mut offsets = Vec::new();
        for (name, data) in entries {
            offsets.push(out.len() as u32);
            let crc = crc_of(data);
            out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
            out.extend_from_slice(&[0, 0]); // version
            out.extend_from_slice(&[0, 0]); // flags
            out.extend_from_slice(&0u16.to_le_bytes()); // method 0
            out.extend_from_slice(&0u16.to_le_bytes()); // time
            out.extend_from_slice(&0u16.to_le_bytes()); // date
            out.extend_from_slice(&crc.to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes()); // comp
            out.extend_from_slice(&(data.len() as u32).to_le_bytes()); // uncomp
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes()); // extra len
            out.write_all(name.as_bytes()).unwrap();
            out.write_all(data).unwrap();
        }
        for ((name, data), offset) in entries.iter().zip(&offsets) {
            let crc = crc_of(data);
            central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
            central.extend_from_slice(&[20, 0]); // version made by
            central.extend_from_slice(&[20, 0]); // version needed
            central.extend_from_slice(&[0, 0]); // flags
            central.extend_from_slice(&0u16.to_le_bytes()); // method
            central.extend_from_slice(&0u16.to_le_bytes()); // time
            central.extend_from_slice(&0u16.to_le_bytes()); // date
            central.extend_from_slice(&crc.to_le_bytes());
            central.extend_from_slice(&(data.len() as u32).to_le_bytes());
            central.extend_from_slice(&(data.len() as u32).to_le_bytes());
            central.extend_from_slice(&(name.len() as u16).to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes()); // extra
            central.extend_from_slice(&0u16.to_le_bytes()); // comment
            central.extend_from_slice(&0u16.to_le_bytes()); // disk
            central.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
            central.extend_from_slice(&0u32.to_le_bytes()); // external attrs
            central.extend_from_slice(&offset.to_le_bytes());
            central.write_all(name.as_bytes()).unwrap();
        }
        let cd_off = out.len() as u32;
        let cd_size = central.len() as u32;
        out.write_all(&central).unwrap();
        out.extend_from_slice(&0x0605_4b50u32.to_le_bytes()); // EOCD sig
        out.extend_from_slice(&[0, 0]); // disk
        out.extend_from_slice(&[0, 0]); // cd disk
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_off.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // comment len
        out
    }

    struct TempRoot(PathBuf);
    impl TempRoot {
        fn new(tag: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "kdr-vfs-{tag}-{}-{}",
                std::process::id(),
                std::thread::current().name().unwrap_or("t")
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(path.join("Data")).unwrap();
            Self(path)
        }
        fn pak(&self, dir: &str, name: &str, entries: &[(&str, &[u8])]) {
            let dir_path = self.0.join(dir);
            std::fs::create_dir_all(&dir_path).unwrap();
            std::fs::write(dir_path.join(name), stored_zip(entries)).unwrap();
        }
        fn file(&self, rel: &str, bytes: &[u8]) {
            let path = self.0.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }
    }
    impl Drop for TempRoot {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The original's whole resolution order in one shot: a working-directory file beats every
    /// pack, a mod pack beats polmis, polmis beats `Data`, and names fold to lower case.
    #[test]
    fn the_originals_priority_order_disk_mod_polmis_data() {
        let root = TempRoot::new("order");
        root.pak("Data", "d.pak", &[("Scripts/logic/a.txt", b"data\n")]);
        root.pak(
            "polmis",
            "m.pak",
            &[
                ("Scripts/Logic/A.txt", b"polmis\n"),
                ("b.txt", b"polmis-only\n"),
            ],
        );
        root.pak(
            "Mods/mymod",
            "mod.pak",
            &[("scripts/logic/a.txt", b"mod\n")],
        );

        // No mod: polmis beats Data, case folds (upper-case query, backslashes too), and a
        // polmis-only name resolves.
        let plain = Assets::with_mod(root.0.clone(), "");
        assert_eq!(
            plain.read_bytes("scripts/logic/a.txt").unwrap(),
            b"polmis\n"
        );
        assert_eq!(
            plain.read_bytes("SCRIPTS\\LOGIC\\A.TXT").unwrap(),
            b"polmis\n"
        );
        assert_eq!(plain.read_bytes("b.txt").unwrap(), b"polmis-only\n");

        // With the mod: the mod's pack beats polmis.
        let modded = Assets::with_mod(root.0.clone(), "mymod");
        assert_eq!(modded.read_bytes("scripts/logic/a.txt").unwrap(), b"mod\n");

        // And a plain working-directory file beats them all.
        root.file("Scripts/logic/a.txt", b"disk\n");
        let with_disk = Assets::with_mod(root.0.clone(), "mymod");
        assert_eq!(
            with_disk.read_bytes("scripts/logic/a.txt").unwrap(),
            b"disk\n"
        );
        // A disk file only the disk knows about resolves too (the overlay is the workdir).
        root.file("Video/logo.h264", b"stream");
        assert_eq!(with_disk.read_bytes("video/logo.h264").unwrap(), b"stream");
    }

    /// The path-shaped API must serve PACK bytes: an indexed pack entry materializes into the
    /// cache once, and every later caller reads that same file.
    #[test]
    fn path_shaped_reads_serve_pack_bytes_through_the_cache() {
        let root = TempRoot::new("cache");
        root.pak("Data", "d.pak", &[("maps/house.mllev", b"LEVELBYTES")]);
        let assets = Assets::with_mod(root.0.clone(), "");

        let path = assets.asset("maps/house.mllev");
        assert!(
            path.starts_with(root.0.join(CACHE_DIR_NAME)),
            "a pack entry materializes under the cache root, got {}",
            path.display()
        );
        assert_eq!(std::fs::read(&path).unwrap(), b"LEVELBYTES");
        // Second call: same path, no re-extraction churn (the file simply exists).
        assert_eq!(assets.asset("maps/house.mllev"), path);
        assert_eq!(
            assets.read_bytes("maps/house.mllev").unwrap(),
            b"LEVELBYTES"
        );
        // A disk-resolved name keeps its real path, not a cache copy.
        root.file("pictures/interface/button.tga", b"TGA");
        let with_disk_file = Assets::with_mod(root.0.clone(), "");
        assert_eq!(
            with_disk_file.asset("pictures/interface/Button.TGA"),
            root.0.join("pictures/interface/button.tga")
        );
        // A miss still answers with the working-directory shape and reads as missing.
        assert!(assets.asset("sounds/none.wav") == root.0.join("sounds/none.wav"));
        assert!(assets.read_bytes("does/not/exist.txt").is_none());
    }

    /// The sound-script scan and the directory listing run over the VFS: pack contents are
    /// listed (lower-cased), and the cache directory never leaks into a listing.
    #[test]
    fn listings_and_sound_scripts_run_over_the_vfs() {
        let root = TempRoot::new("list");
        root.pak(
            "Data",
            "d.pak",
            &[
                ("Scripts/Sound/character.seng", b"[character]\n"),
                ("Scripts/Sound/effects.seng", b"[effects]\n"),
                ("Scripts/logic/other.txt", b"x"),
            ],
        );
        root.file("Scripts/Sound/extra.seng", b"[extra]\n");
        let assets = Assets::with_mod(root.0.clone(), "");

        let scripts = assets.sound_scripts();
        let names: Vec<&str> = scripts.iter().map(|(path, _)| path.as_str()).collect();
        assert_eq!(
            names,
            [
                "scripts/sound/character.seng",
                "scripts/sound/effects.seng",
                "scripts/sound/extra.seng",
            ]
        );
        assert_eq!(scripts[2].1, "[extra]\n");

        let listing = assets.list_directory("Scripts/Sound");
        assert_eq!(
            listing,
            vec![
                "scripts/sound/character.seng",
                "scripts/sound/effects.seng",
                "scripts/sound/extra.seng",
            ]
        );
        // Listing the working-directory root offers neither the port's own cache nor the
        // remaster's dev extract.
        assert!(!assets
            .list_directory("")
            .contains(&CACHE_DIR_NAME.to_owned()));
        assert!(!assets
            .list_directory("")
            .contains(&"data_unpacked".to_owned()));
    }

    /// (сток ВЗ): macOS кладёт при любом копировании рядом с файлами AppleDouble-форки
    /// (`._*`) и `.DS_Store`. Это мусор копирования, а не данные игры — оригинал их не видит,
    /// потому что читает паки, а рабочий каталог — как есть; disk-индекс порта обязан вести
    /// себя так же, иначе листинги (`sound_scripts`, `list_directory`, листинг актов
    /// `pol/runtime.rs`) получают фантомные записи.
    #[test]
    fn the_disk_overlay_skips_appledouble_and_finder_files() {
        let root = TempRoot::new("appledouble");
        root.file("Scripts/Logic/start.txt", b"real data");
        root.file("Scripts/Logic/._start.txt", b"resource fork");
        root.file("Scripts/Logic/._.DS_Store", b"nested fork");
        root.file(".DS_Store", b"finder");

        let assets = Assets::with_mod(root.0.clone(), "");
        assert_eq!(
            assets.read_bytes("scripts/logic/start.txt").unwrap(),
            b"real data"
        );
        // The protection is in what the engine is OFFERED: listings stay clean...
        assert_eq!(
            assets.list_directory("Scripts/Logic"),
            vec!["scripts/logic/start.txt"]
        );
        assert!(!assets
            .list_directory("")
            .iter()
            .any(|name| { name == ".ds_store" || name.starts_with("._") || name.contains("/._") }));
        // (A path-shaped lookup of an explicitly named fork falls through to the
        // working-directory miss shape, exactly as before the VFS switch -- the engine never
        // asks for one, and the protection that matters is the listing above.)
    }

    /// `Data_unpacked` — не источник: даже лежащая в нём одноимённая копия не перекрывает пак
    /// для ИГРОВОГО логического имени. Замок против соблазна «вернуть оверлей ради тестов».
    /// (Сам каталог по его собственному имени `data_unpacked/...` диску виден — как и
    /// оригиналу: это настоящий подкаталог рабочего каталога.)
    #[test]
    fn data_unpacked_is_not_a_source() {
        let root = TempRoot::new("nounpack");
        root.pak("Data", "d.pak", &[("scripts/logic/a.txt", b"pack\n")]);
        root.file(
            "Data_unpacked/kdr_scripts/Scripts/logic/a.txt",
            b"unpacked\n",
        );

        let assets = Assets::with_mod(root.0.clone(), "");
        assert_eq!(
            assets.read_bytes("scripts/logic/a.txt").unwrap(),
            b"pack\n",
            "the unpacked copy lives under its own prefix and never shadows the pack"
        );
        // And the dev extract is not OFFERED anywhere: no listing, no path resolution.
        assert!(assets.asset("scripts/logic/a.txt").is_file());
        assert!(assets
            .list_directory("scripts/logic")
            .iter()
            .all(|name| !name.starts_with("data_unpacked")));
    }
}

#[cfg(test)]
mod audio_tests {
    use super::*;

    fn game_dir() -> Option<PathBuf> {
        let base = crate::test_support::paths::game_dir();
        base.join("Data/kdr_sounds.pak").is_file().then_some(base)
    }

    /// The variant string `sub_558650` builds is LOWER-CASE, and the packed file it names is
    /// not (`Sounds/weapons/Amc4_s.wav`, capital A). The audio engine therefore cannot resolve
    /// it by joining paths: it goes through the VFS, which folds case. This test is the one
    /// that fails if it ever stops doing so.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn the_audio_file_source_resolves_a_lower_cased_variant_to_a_packed_file() {
        let Some(base) = game_dir() else {
            return;
        };
        let assets = Assets::new(base);
        let files = assets.file_source();
        let variant = crate::logic::sound::variant_path("weapons/Amc4_s");
        assert_eq!(variant, "sounds/weapons/amc4_s.wav");
        let bytes = files
            .read(&variant)
            .expect("shot sound resolves out of the pak");
        assert_eq!(&bytes[..4], b"RIFF", "and it really is the WAV file");
        // A character voice and an object slot go through the same source, and the object slot
        // arrives with a BACKSLASH straight out of the `.mllev` property string.
        assert!(files
            .read(&crate::logic::sound::unit_variant_path("guard/death_01"))
            .is_some());
        assert!(files
            .read(&crate::logic::sound::plain_variant_path(
                "doors\\wood_door_03"
            ))
            .is_some());
        // ...and a name the data does not ship answers `None` rather than panicking.
        assert!(files.read("sounds/none.wav").is_none());
    }

    /// The engine takes its sound scripts by extension, not by name (`sub_4F21C0`). Reproduced
    /// here against the shipped set, and against the group names the port emits with: every one
    /// of them has to be a block some shipped script defines, or the emit would resolve nothing.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn every_group_the_port_names_is_defined_by_a_shipped_seng_script() {
        use crate::logic::sound as snd;
        let Some(base) = game_dir() else {
            return;
        };
        let scripts = Assets::new(base).sound_scripts();
        let names: Vec<&str> = scripts.iter().map(|(path, _)| path.as_str()).collect();
        assert_eq!(
            names,
            [
                "scripts/sound/character.seng",
                "scripts/sound/debug.seng",
                "scripts/sound/effects.seng",
                "scripts/sound/gamelevel.seng",
                "scripts/sound/interface.seng",
                "scripts/sound/logic.seng",
                "scripts/sound/music.seng",
                "scripts/sound/sound.seng",
            ]
        );
        let mut defined: Vec<String> = Vec::new();
        for (path, text) in &scripts {
            for def in muffle::parse_str(text).unwrap_or_else(|e| panic!("{path}: {e:?}")) {
                defined.push(def.name);
            }
        }
        for group in [
            snd::GROUP_ONETIME,
            snd::GROUP_LOGIC_2D,
            snd::GROUP_AMB_ONETIME,
            snd::GROUP_LOOPING,
            snd::GROUP_LODINAMIC,
            snd::GROUP_LODINAMIC_CYCLED,
            snd::GROUP_LOAMBIENT,
            snd::GROUP_CHARACTER,
            snd::GROUP_CHARACTER_2D,
        ] {
            assert!(
                defined.iter().any(|name| name == group),
                "group `{group}` is named by the port but by no shipped .seng script"
            );
        }
        // A name that is NOT a group must not accidentally be one -- this is what would happen if
        // the port ever passed a FILE where a group belongs.
        assert!(!defined.iter().any(|name| name == "weapons/amc4_s"));
    }
}
