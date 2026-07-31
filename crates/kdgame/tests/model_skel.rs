//! Headless real-data gate for `.SKEL` (`crates/kdgame/recon/SKEL-FORMAT.md`): every shipped
//! animation clip parses to the exact end of file.
//!
//! `.SKEL` ships in two independent populations that only sum to the documented total when both
//! are counted: `datavz/Animations/Anims` (untouched Power-of-Law-Missions stock assets) and
//! `kdr_animations/Animations/anims` (KDR's own). A case-sensitive walk for `*.SKEL` undercounts
//! by 51 files whose extension is differently cased (e.g. `*.Skel`), so this uses a
//! case-insensitive match, matching how the format was measured while pinning it.

use kdgame::model::skel::{Skel, SkelErrorKind};
use std::path::{Path, PathBuf};

const DEFAULT_DATA_UNPACKED: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked";

/// Measured directly against the shipped corpus: `datavz/Animations/Anims` (1167) +
/// `kdr_animations/Animations/anims` (1294). See `SKEL-FORMAT.md`'s "Where the corpus lives"
/// section for how that split was found.
const SHIPPED_SKEL_FILES: usize = 2461;

fn data_unpacked_dir() -> PathBuf {
    std::env::var_os("KDR_DATA_UNPACKED")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_DATA_UNPACKED))
}

/// All shipped `.SKEL` files, found case-insensitively (see module doc). Walks the whole
/// `Data_unpacked` tree rather than a single subdirectory because the corpus is split across two
/// top-level directories.
fn find_skel_files(root: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if path.is_dir() {
            find_skel_files(&path, out);
        } else if path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("skel"))
        {
            out.push(path);
        }
    }
}

fn skel_files() -> Vec<PathBuf> {
    let root = data_unpacked_dir();
    if !root.is_dir() {
        eprintln!("skip: KDR .SKEL corpus unavailable ({})", root.display());
        return Vec::new();
    }
    let mut files = Vec::new();
    find_skel_files(&root, &mut files);
    files.sort();
    files
}

#[test]
fn every_shipped_skel_file_parses_to_the_exact_end_of_file() {
    let files = skel_files();
    if files.is_empty() {
        return;
    }
    assert_eq!(files.len(), SHIPPED_SKEL_FILES);

    let mut failures: Vec<String> = Vec::new();
    for path in &files {
        let name = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or_default();
        let bytes = std::fs::read(path).unwrap_or_else(|error| {
            panic!("read {}: {error}", path.display());
        });
        if let Err(error) = Skel::parse(name, &bytes) {
            failures.push(format!("{}: {error}", path.display()));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} .SKEL files failed to parse to exact EOF:\n{}",
        failures.len(),
        files.len(),
        failures.join("\n")
    );
}

#[test]
fn bone_counts_and_track_shapes_stay_inside_measured_corpus_bounds() {
    // Sanity bounds measured while pinning the format (see SKEL-FORMAT.md's "Corpus facts"): if
    // these are ever violated by a reader regression rather than new shipped content, something
    // is very likely reading the wrong fields as counts.
    let files = skel_files();
    if files.is_empty() {
        return;
    }
    let (mut max_bones, mut max_keys) = (0usize, 0usize);
    let mut zero_key_tracks = 0usize;
    for path in &files {
        let name = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or_default();
        let bytes = std::fs::read(path).expect("read .SKEL");
        let skel = Skel::parse(name, &bytes).unwrap_or_else(|error| {
            panic!("{name}.SKEL must parse: {error}");
        });
        max_bones = max_bones.max(skel.bones.len());
        let mut track_keys = |rot: usize, pos: usize| {
            max_keys = max_keys.max(rot).max(pos);
            if rot == 0 || pos == 0 {
                zero_key_tracks += 1;
            }
        };
        track_keys(skel.root.rotation.len(), skel.root.position.len());
        for bone in &skel.bones {
            track_keys(bone.track.rotation.len(), bone.track.position.len());
        }
    }
    // Measured corpus maximum was 123 bones / 749 keys; generous headroom for modded content
    // while still catching "read boneCount where rotCount belongs" style regressions.
    assert!(
        max_bones <= 4096,
        "unexpectedly large bone count: {max_bones}"
    );
    assert!(
        max_keys <= 100_000,
        "unexpectedly large key count: {max_keys}"
    );
    // 0/2461 shipped files had rotCount or posCount fixed at 0 for any track.
    assert_eq!(zero_key_tracks, 0);
}

#[test]
fn a_synthetic_bad_magic_file_is_rejected_the_same_way_a_shipped_file_would_be() {
    // A minimal end-to-end check that the corpus gate above and the reader agree on failure
    // shape, without needing real data available.
    let error = Skel::parse("synthetic", b"NOPE\0\0\0\0\0\0\0\0\0").unwrap_err();
    assert!(matches!(error.kind, SkelErrorKind::BadMagic { .. }));
}
