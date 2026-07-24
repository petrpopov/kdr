//! GROUND-TRUTH oracle (Task 9): prove `Repository::restore`/`store` are byte-exact against real
//! `.mllev` game map files, not just hand-built fixtures — the `storage` analogue of `mll_fs`'s
//! `data_unpacked_oracle.rs`.
//!
//! `recon/FORMAT.md` (Task 1) establishes that each `.mllev` embeds an ARRAY of independent
//! `Storage::Repository` streams (the "mesh" array), every one tagged `"MASCEV04"`, with a
//! 7-class type table and an RLE class-index table. Crucially, a repository stream is
//! *self-delimiting*: reading tag -> version -> type-table -> num_objects -> RLE -> blobs
//! consumes EXACTLY the repository's own bytes and stops precisely where the next thing (either
//! the next repo's small inter-element header, or the "floors" node-tree section after the last
//! element) begins. That property is what both tests below exploit.
//!
//! Env-gated like `mll_fs`'s real-data tests: skips cleanly when the game drive isn't mounted, so
//! the suite stays green in environments without the real data. Honors `$KDR_MAPS` as an override.

use mll_core::io::{IbinStream, ObinStream};
use std::path::{Path, PathBuf};
use storage::persistent::RawPersistent;
use storage::registry::Registry;
use storage::repository::Repository;

/// The fixed Storage tag every mesh-array repository in every `.mllev` carries (recon/FORMAT.md
/// §3), NUL-terminated the way `IbinStream::read_cstr`/`ObinStream::write_cstr` frame strings.
const TAG: &[u8] = b"MASCEV04\0";

/// `$KDR_MAPS` override, else the default T7 drive path — `None` if neither is a directory (drive
/// not mounted / running off the dev machine). Mirrors `mll_fs`'s `data_unpacked_oracle.rs`.
fn maps_dir() -> Option<PathBuf> {
    let p = std::env::var("KDR_MAPS").unwrap_or_else(|_| {
        "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_maps/Maps".to_string()
    });
    let p = PathBuf::from(p);
    p.is_dir().then_some(p)
}

/// Every `.mllev` file directly inside `dir`, sorted for deterministic test output.
fn mllev_files(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("read_dir {}: {e}", dir.display()))
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("mllev"))
        .collect();
    v.sort();
    v
}

/// The byte index of the first occurrence of the NUL-terminated tag `"MASCEV04\0"` in `bytes` —
/// the start of the file's first mesh `Repository`. Simple sliding-window search (the tag is only
/// 9 bytes; the file is a few MB, so this is plenty fast for a test).
fn first_repo_offset(bytes: &[u8]) -> Option<usize> {
    bytes.windows(TAG.len()).position(|w| w == TAG)
}

/// Peek a repository's type-table class names, WITHOUT touching the shared `IbinStream` the real
/// restore will use — only so the test knows which classes to register beforehand.
/// Layout (recon/FORMAT.md §3): `cstr tag, u32 version_major, u32 version_minor, u32 num_classes,
/// cstr[num_classes] class_names`.
fn peek_class_names(bytes: &[u8], tag_off: usize) -> Vec<String> {
    let mut r = IbinStream::new(&bytes[tag_off..]);
    let _tag = r.read_cstr().expect("tag");
    let _version_major = r.read_u32().expect("version.major");
    let _version_minor = r.read_u32().expect("version.minor");
    let num_classes = r.read_u32().expect("num_classes");
    (0..num_classes)
        .map(|_| r.read_cstr().expect("class name"))
        .collect()
}

/// Build a `Registry` with `names` registered IN FILE ORDER, so `ClassId` (registration ordinal)
/// equals each class's position in this repository's own type table — exactly what
/// `Repository::restore`/`store` need to round-trip the RLE class-index table byte-exactly. Every
/// class is opaque to us (`vis`/`vis_mesh` own the real field schemas — not yet ported), so we
/// back all of them with `RawPersistent::from_slot`, which just keeps the blob verbatim.
fn registry_for(names: &[String]) -> Registry {
    let mut reg = Registry::new();
    for name in names {
        reg.register(name, None, |c, s| {
            Ok(Box::new(RawPersistent::from_slot(c, s)))
        });
    }
    reg
}

/// Restore the one repository starting at `tag_off`, re-serialize it, and assert the
/// re-serialization is byte-identical to the original span `bytes[tag_off .. tag_off+consumed]`
/// (the core byte-exact check every call site below relies on). Returns `(consumed, repo.len())`.
fn restore_and_assert_byte_exact(bytes: &[u8], tag_off: usize, ctx: &str) -> (usize, usize) {
    let names = peek_class_names(bytes, tag_off);
    let reg = registry_for(&names);

    let mut r = IbinStream::new(&bytes[tag_off..]);
    let repo = Repository::restore(&mut r, "MASCEV04", &reg)
        .unwrap_or_else(|e| panic!("restore failed for {ctx}: {e:?}"));
    let consumed = r.tell();

    let mut w = ObinStream::new();
    repo.store(&mut w, |cid| reg.info(cid).name.as_str());
    assert_eq!(
        w.as_bytes(),
        &bytes[tag_off..tag_off + consumed],
        "re-serialized repo != original bytes for {ctx}"
    );

    (consumed, repo.len())
}

/// Breadth check: the FIRST mesh repository of every `.mllev` map round-trips byte-exact.
#[test]
fn first_mesh_repo_roundtrips_byte_exact() {
    let Some(dir) = maps_dir() else {
        eprintln!("KDR_MAPS not present — skipping");
        return;
    };
    let files = mllev_files(&dir);

    let mut checked = 0usize;
    let mut total_objects = 0usize;
    for path in &files {
        let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        let tag_off = first_repo_offset(&bytes)
            .unwrap_or_else(|| panic!("no MASCEV04 repo in {}", path.display()));

        let ctx = path.display().to_string();
        let (consumed, len) = restore_and_assert_byte_exact(&bytes, tag_off, &ctx);
        assert!(len > 0, "empty repo in {ctx}");

        // Secondary cross-check: the u32 immediately before the tag is the array framing's
        // declared block_size for this repo (recon/FORMAT.md §2/§4) — our reader should have
        // consumed exactly that many bytes.
        if tag_off >= 4 {
            let block_size = u32::from_le_bytes(bytes[tag_off - 4..tag_off].try_into().unwrap());
            assert_eq!(
                block_size as usize, consumed,
                "block_size field != bytes our reader consumed for {ctx}"
            );
        }

        total_objects += len;
        checked += 1;
    }

    eprintln!(
        "ground-truth oracle: {checked} maps checked, {total_objects} objects round-tripped byte-exact (first repo of each)"
    );
    assert!(checked >= 30, "expected ~32 maps, checked {checked}");
}

/// Depth check: walk the ENTIRE mesh-repo array of one map (`bar.mllev`, 216 elements per
/// recon/FORMAT.md — or the first map found, if `bar.mllev` is absent), round-tripping every
/// single repository byte-exact, not just the first.
///
/// Implementation choice: rather than reverse-engineering the inter-element array framing (two
/// different header shapes documented in recon/FORMAT.md §2 — a long form before element 0, a
/// short "index string" form for i=1..N-1 — both owned by `vis_mesh`, out of `storage`'s scope),
/// each repo is restored (self-delimiting, per the module doc comment above), and the next tag is
/// found by searching a SMALL window (64 bytes, matching the short inter-element header's size)
/// right after the bytes just consumed. This is robust to framing details we haven't modeled, and
/// it also naturally stops at the true end of the array: manual byte-scanning `bar.mllev` found
/// 218 raw `"MASCEV04\0"` occurrences in the whole 5 MB file, but only 216 are real array
/// elements — the other 2 are coincidental matches deep inside unrelated binary blob data much
/// further into the file (a instance of the same coincidental-byte-match pitfall recon/FORMAT.md
/// §1/§6 already documents for shorter strings). A blind whole-file tag scan would over-count;
/// bounding the search to the small window right after each consumed repo does not.
#[test]
fn all_repos_in_one_map_roundtrip_byte_exact() {
    let Some(dir) = maps_dir() else {
        eprintln!("KDR_MAPS not present — skipping");
        return;
    };
    let files = mllev_files(&dir);
    let path = files
        .iter()
        .find(|p| p.file_name().and_then(|n| n.to_str()) == Some("bar.mllev"))
        .or_else(|| files.first())
        .unwrap_or_else(|| panic!("no .mllev files found in {}", dir.display()));

    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let mut tag_off =
        first_repo_offset(&bytes).unwrap_or_else(|| panic!("no MASCEV04 repo in {:?}", path));

    const INTER_ELEMENT_WINDOW: usize = 64;
    let mut checked = 0usize;
    loop {
        let ctx = format!("{} repo #{checked} @ 0x{tag_off:x}", path.display());
        let (consumed, len) = restore_and_assert_byte_exact(&bytes, tag_off, &ctx);
        assert!(len > 0, "empty repo in {ctx}");
        checked += 1;

        let search_start = tag_off + consumed;
        let search_end = (search_start + INTER_ELEMENT_WINDOW + TAG.len()).min(bytes.len());
        if search_start >= bytes.len() {
            break;
        }
        match bytes[search_start..search_end]
            .windows(TAG.len())
            .position(|w| w == TAG)
        {
            Some(rel) => tag_off = search_start + rel,
            None => break,
        }
    }

    eprintln!(
        "depth oracle: {checked} repositories round-tripped byte-exact in {}",
        path.display()
    );
    assert!(
        checked >= 50,
        "expected >=50 repos round-tripped in {}, got {checked}",
        path.display()
    );
}
