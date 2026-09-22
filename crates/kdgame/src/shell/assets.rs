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

    /// `scripts/interface/<Name>.txt` screen definition — the path `sub_48A730` builds out of the
    /// factory's own `"scripts/interface/"` prefix and `".txt"` suffix.
    ///
    /// ⭐ Resolved through the overlay index, not by joining `kdr_scripts` directly. Ten of the
    /// engine's screens are shipped ONLY in the `datavz` overlay — `PanicScreen.txt` among them,
    /// under a capital-`I` `Scripts/Interface/` at that — and a direct join could not see any of
    /// them. `HANDOFF.md` had `FormMgr::enter_panic` blocked on "`PanicScreen.txt` is not in the
    /// KDR packs"; it is, and this join was the reason it looked as though it was not.
    pub fn screen_file(&self, name: &str) -> PathBuf {
        self.index
            .get(&normalize_logical(&format!("Scripts/interface/{name}.txt")))
            .cloned()
            // Not indexed (a not-yet-shipped name, or an `Assets` over a root that does not
            // exist): name the file where the PRIMARY overlay would put it, which is what this
            // function returned unconditionally before the index lookup was added.
            .unwrap_or_else(|| self.scripts().join("interface").join(format!("{name}.txt")))
    }

    /// M8.1: `fonts/<name>.mlf`, the path `FontMgr` builds.
    ///
    /// Both halves are literals in the manager's own constructor (`sub_4B89E0`, `0x4B89E0`, which
    /// stores `"fonts/"` at `this+40` and `".mlf"` at `this+44`) and `sub_4B9130` concatenates
    /// them around the caller's name. Resolved through the overlay index like every other asset,
    /// so a mod that ships its own font wins the same way it wins for a texture.
    pub fn font(&self, name: &str) -> PathBuf {
        self.asset(&format!("fonts/{name}.mlf"))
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

    /// Boot-film logical name → the `.ogg` soundtrack the remaster ships beside the
    /// original Bink (`[ДАН]`: каждый `Video/*.bik` несёт аудиодорожку, ремастер положил
    /// `<имя>.ogg` рядом; `binks-kdr/*.bik` немые — их дорожек нет). Логический путь для
    /// `muffle::Sound::play_stream_once` (KDR-127), разрешается оверлейным индексом.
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
        self.index.get(&normalize_logical(logical)).cloned()
    }

    /// The overlay index as a `Send + Sync` file source for the audio engine.
    ///
    /// [`Assets`] itself is handed round as an `Rc` and so cannot cross the thread boundary
    /// `muffle::FileSource` requires (the decode thread reads through it). The index is a plain
    /// map of already-resolved paths, so a snapshot of it is all the audio engine needs, and
    /// taking one at boot keeps sound resolution on exactly the same overlay order — including
    /// `kdr_sounds_new` shadowing `kdr_sounds` — that textures and maps already use.
    #[must_use]
    pub fn file_source(&self) -> std::sync::Arc<dyn muffle::FileSource> {
        std::sync::Arc::new(IndexedFiles {
            index: self.index.clone(),
        })
    }

    /// Every `.seng` sound script in the overlays, as `(logical path, text)`, in path order.
    ///
    /// The original does not name its sound scripts: `sub_4F21C0` walks a directory listing and
    /// takes every entry whose extension compares equal to `".seng"`. Reproduced here over the
    /// index, which is the port's directory listing — restricted to `Scripts/Sound/`, which is
    /// the directory the shipped scripts live in. Without the prefix the last overlay root (the
    /// install directory itself) yields every script a SECOND time under its
    /// `Data_unpacked/kdr_scripts/...` spelling, and the engine scans one directory, not a tree.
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
                let bytes = fs::read(self.index.get(path)?).ok()?;
                Some((path.clone(), String::from_utf8_lossy(&bytes).into_owned()))
            })
            .collect()
    }

    /// ≙ `sub_4AB920` — перечисление ОДНОГО каталога по логическому пути.
    ///
    /// Оригинал перебирает каталог настоящим `FindFirstFile`; у порта каталог — это оверлейный
    /// индекс, поэтому берутся ключи, лежащие НЕПОСРЕДСТВЕННО под `prefix` (вложенные подкаталоги
    /// не разворачиваются: движок читает один уровень, а не дерево). Тот же приём, что у
    /// [`Assets::sound_scripts`], и по той же причине ограничен префиксом: последний оверлейный
    /// корень — сам каталог установки, и без ограничения каждый файл пришёл бы вторым написанием
    /// `Data_unpacked/...`.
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

/// A snapshot of the overlay index that reads bytes by logical path. See [`Assets::file_source`].
struct IndexedFiles {
    index: HashMap<String, PathBuf>,
}

impl muffle::FileSource for IndexedFiles {
    fn read(&self, vfs_path: &str) -> Option<Vec<u8>> {
        fs::read(self.index.get(&normalize_logical(vfs_path))?).ok()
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
        // Волна 0 (сток ВЗ): macOS при любом копировании дерева кладёт рядом AppleDouble-форки
        // (`._*`) и `.DS_Store`; на свежем ВЗ-сборе таких 52. Это метаданные копирования, а не
        // данные игры — оригинал их не видит, потому что читает паки, а не каталог; индекс порта
        // обязан вести себя так же, иначе листинги (`sound_scripts`, `list_directory`, листинг
        // актов `pol/runtime.rs`) получают фантомные записи.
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

#[cfg(test)]
mod index_tests {
    use super::*;

    /// Волна 0 (сток ВЗ): macOS кладёт при любом копировании рядом с файлами AppleDouble-форки
    /// (`._*`) и `.DS_Store`; на свежем ВЗ-дереве таких 52. Это мусор, а не данные игры: индекс
    /// обязан их не видеть, иначе `sound_scripts`/`list_directory`/листинг актов получают фантомные
    /// записи (например `._xxx.act` выглядит для `pol/runtime.rs` листинга ещё одним актом).
    #[test]
    fn the_overlay_index_skips_appledouble_and_finder_files() {
        let root = std::env::temp_dir().join(format!(
            "kdr-appledouble-{}-{}",
            std::process::id(),
            std::thread::current()
                .name()
                .unwrap_or("idx-test")
                .to_owned()
        ));
        let scripts = root.join("Data_unpacked/kdr_scripts/Scripts/Logic");
        std::fs::create_dir_all(&scripts).unwrap();
        std::fs::write(scripts.join("._start.txt"), b"resource fork").unwrap();
        std::fs::write(scripts.join("._.DS_Store"), b"nested fork").unwrap();
        std::fs::write(root.join("Data_unpacked/kdr_scripts/.DS_Store"), b"finder").unwrap();
        std::fs::write(scripts.join("start.txt"), b"real data").unwrap();

        let assets = Assets::new(root.clone());
        assert!(
            assets.index.contains_key("scripts/logic/start.txt"),
            "настоящие данные индексируются как раньше"
        );
        let junk: Vec<&String> = assets
            .index
            .keys()
            .filter(|key| {
                key.starts_with("._")
                    || key.contains("/._")
                    || key.ends_with(".ds_store")
                    || key.ends_with("/.ds_store")
                    || *key == ".ds_store"
            })
            .collect();
        assert!(
            junk.is_empty(),
            "AppleDouble/.DS_Store не должны попадать в индекс, а там: {junk:?}"
        );

        std::fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(test)]
mod audio_tests {
    use super::*;

    fn game_dir() -> Option<PathBuf> {
        let base = PathBuf::from(
            std::env::var_os("KDR_GAME_DIR")
                .unwrap_or_else(|| "/Volumes/T7/Games/ParadiseCrackedRemaster".into()),
        );
        base.join("Data_unpacked/kdr_sounds")
            .is_dir()
            .then_some(base)
    }

    /// The variant string `sub_558650` builds is LOWER-CASE, and the shipped file it names is not
    /// (`Sounds/weapons/Amc4_s.wav`, capital A). The audio engine therefore cannot resolve it by
    /// joining paths: it has to go through the same case-folded overlay index the rest of the port
    /// uses. This test is the one that fails if it ever stops doing so.
    #[test]
    fn the_audio_file_source_resolves_a_lower_cased_variant_to_a_differently_cased_file() {
        let Some(base) = game_dir() else {
            return;
        };
        let assets = Assets::new(base.clone());
        let files = assets.file_source();
        let variant = crate::logic::sound::variant_path("weapons/Amc4_s");
        assert_eq!(variant, "sounds/weapons/amc4_s.wav");
        let bytes = files.read(&variant).expect("shot sound resolves");
        assert_eq!(&bytes[..4], b"RIFF", "and it really is the WAV file");
        // The on-disk spelling differs in case, which is the whole point.
        let on_disk = base.join("Data_unpacked/kdr_sounds/Sounds/weapons/Amc4_s.wav");
        assert!(on_disk.is_file());
        assert_eq!(bytes.len() as u64, on_disk.metadata().unwrap().len());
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
