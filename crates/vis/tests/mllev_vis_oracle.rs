//! GROUND-TRUTH oracle: restore real `.mllev` maps through vis's TYPED factories (register_all) and
//! assert byte-exact re-serialization — the typed analogue of storage's opaque `mllev_ground_truth`.
//! Every `[Vis.*]` object body is now read/written field-by-field (Node transforms, Shape/Piece
//! refs+OptionSet, Material strings, Channel<T> flat arrays); a wrong field size/order shifts bytes
//! and fails immediately. Env-gated on `$KDR_MAPS`; skips cleanly when the drive isn't mounted.

use mll_core::io::{IbinStream, ObinStream};
use std::path::{Path, PathBuf};
use storage::registry::Registry;
use storage::repository::Repository;

const TAG: &[u8] = b"MASCEV04\0";

fn maps_dir() -> Option<PathBuf> {
    let p = std::env::var("KDR_MAPS").unwrap_or_else(|_| {
        "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_maps/Maps".to_string()
    });
    let p = PathBuf::from(p);
    p.is_dir().then_some(p)
}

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

fn first_repo_offset(bytes: &[u8]) -> Option<usize> {
    bytes.windows(TAG.len()).position(|w| w == TAG)
}

/// Walk the repo header exactly like `Repository::restore` (tag, version, type table, num_objects,
/// RLE class-index table) to locate each object blob as `(abs_offset, len)`. Used only by the
/// sabotage test to aim a byte flip at raw payload (the interior of the largest object — always a
/// flat-array `Channel<T>` in a mesh repo, so no length/tag/count field is nearby to derail the
/// strict typed reader).
fn object_blobs(bytes: &[u8], tag_off: usize) -> Vec<(usize, usize)> {
    let mut r = IbinStream::new(&bytes[tag_off..]);
    r.read_cstr().unwrap(); // tag
    r.read_u32().unwrap(); // version.major
    r.read_u32().unwrap(); // version.minor
    let num_classes = r.read_u32().unwrap();
    for _ in 0..num_classes {
        r.read_cstr().unwrap();
    }
    let num_objects = r.read_u32().unwrap() as usize;
    let mut counted = 0usize;
    while counted < num_objects {
        r.read_u32().unwrap(); // class-table index
        counted += r.read_u32().unwrap() as usize; // run
    }
    let mut blobs = Vec::with_capacity(num_objects);
    for _ in 0..num_objects {
        let len = r.read_u32().unwrap() as usize;
        let abs = tag_off + r.tell();
        r.read_bytes(len).unwrap();
        blobs.push((abs, len));
    }
    blobs
}

fn vis_registry() -> Registry {
    let mut reg = Registry::new();
    vis::register_all(&mut reg);
    reg
}

/// Restore the repo at `tag_off` through vis's typed factories, re-store it, assert byte-identical
/// to the original span. Returns `(consumed, repo_len)`.
fn restore_and_assert_byte_exact(
    bytes: &[u8],
    tag_off: usize,
    reg: &Registry,
    ctx: &str,
) -> (usize, usize) {
    let mut r = IbinStream::new(&bytes[tag_off..]);
    let repo = Repository::restore(&mut r, "MASCEV04", reg)
        .unwrap_or_else(|e| panic!("typed restore failed for {ctx}: {e:?}"));
    let consumed = r.tell();

    let mut w = ObinStream::new();
    repo.store(&mut w, |cid| reg.info(cid).name.as_str());
    assert_eq!(
        w.as_bytes(),
        &bytes[tag_off..tag_off + consumed],
        "typed re-serialized repo != original bytes for {ctx}"
    );
    (consumed, repo.len())
}

/// Breadth: the FIRST mesh repo of every map round-trips byte-exact through the typed model, and at
/// least one object downcasts to each expected vis type (proves factories are typed, not opaque).
#[test]
fn first_mesh_repo_roundtrips_byte_exact_typed() {
    let Some(dir) = maps_dir() else {
        eprintln!("KDR_MAPS not present — skipping");
        return;
    };
    let reg = vis_registry();
    let files = mllev_files(&dir);
    let mut checked = 0usize;
    let mut total_objects = 0usize;

    for path in &files {
        let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        let tag_off = first_repo_offset(&bytes)
            .unwrap_or_else(|| panic!("no MASCEV04 repo in {}", path.display()));
        let ctx = path.display().to_string();
        let (consumed, len) = restore_and_assert_byte_exact(&bytes, tag_off, &reg, &ctx);
        assert!(len > 0, "empty repo in {ctx}");

        // block_size cross-check (the u32 right before the tag = this repo's declared size).
        if tag_off >= 4 {
            let block_size = u32::from_le_bytes(bytes[tag_off - 4..tag_off].try_into().unwrap());
            assert_eq!(
                block_size as usize, consumed,
                "block_size != consumed for {ctx}"
            );
        }
        total_objects += len;
        checked += 1;
    }

    // Typed proof: restore the first map's first repo and downcast one object of each expected type.
    let bytes = std::fs::read(&files[0]).unwrap();
    let off = first_repo_offset(&bytes).unwrap();
    let mut r = IbinStream::new(&bytes[off..]);
    let repo = Repository::restore(&mut r, "MASCEV04", &reg).unwrap();
    let has = |name: &str| {
        let cid = reg.class_by_name(name).unwrap();
        repo.get_objects(cid).count() > 0
    };
    assert!(has("[Vis.Node]") && has("[Vis.Shape]") && has("[Vis.Material]"));
    assert!(has("[Vis.Channel<Position3>]") && has("[Vis.Channel<Index16>]"));
    // and the Node really is a typed vis::node::Node
    let ncid = reg.class_by_name("[Vis.Node]").unwrap();
    let node = repo.get_objects(ncid).next().unwrap();
    assert!(node.as_any().downcast_ref::<vis::node::Node>().is_some());

    eprintln!(
        "vis typed oracle: {checked} maps, {total_objects} [Vis.*] objects round-tripped byte-exact"
    );
    assert!(checked >= 30, "expected ~32 maps, checked {checked}");
}

/// Depth: walk the ENTIRE mesh-repo array of one map (bar.mllev, or the first found) typed.
/// Same self-delimiting + small-window next-tag search as storage's depth test.
#[test]
fn all_repos_in_one_map_roundtrip_byte_exact_typed() {
    let Some(dir) = maps_dir() else {
        eprintln!("KDR_MAPS not present — skipping");
        return;
    };
    let reg = vis_registry();
    let files = mllev_files(&dir);
    let path = files
        .iter()
        .find(|p| p.file_name().and_then(|n| n.to_str()) == Some("bar.mllev"))
        .or_else(|| files.first())
        .unwrap_or_else(|| panic!("no .mllev files in {}", dir.display()));

    let bytes = std::fs::read(path).unwrap();
    let mut tag_off = first_repo_offset(&bytes).unwrap();
    const INTER_ELEMENT_WINDOW: usize = 64;
    let mut checked = 0usize;
    loop {
        let ctx = format!("{} repo #{checked} @ 0x{tag_off:x}", path.display());
        let (consumed, len) = restore_and_assert_byte_exact(&bytes, tag_off, &reg, &ctx);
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
        "vis typed depth oracle: {checked} repos byte-exact in {}",
        path.display()
    );
    assert!(checked >= 50, "expected >=50 repos, got {checked}");
}

/// Sabotage — the comparator must actually catch corruption:
/// (a) a mutated blob byte is carried through the typed round-trip (so re-store != original), and
/// (b) an unknown class tag in the type table makes restore fail.
#[test]
fn sabotage_is_detected() {
    let Some(dir) = maps_dir() else {
        eprintln!("KDR_MAPS not present — skipping");
        return;
    };
    let reg = vis_registry();
    let files = mllev_files(&dir);
    let bytes = std::fs::read(&files[0]).unwrap();
    let off = first_repo_offset(&bytes).unwrap();

    // Baseline: consume the first repo to learn its byte span.
    let (consumed, _) = restore_and_assert_byte_exact(&bytes, off, &reg, "baseline");

    // (a) перевернуть байт глубоко внутри blob'а САМОГО БОЛЬШОГО объекта и сохранить заново:
    // типизированная модель обязана нести переворот дословно — вывод отличается от исходного
    // отрезка. Самый большой объект mesh-репо — всегда плоский массив `Channel<T>` (геометрия), его
    // внутренность — чистая числовая нагрузка без полей длины/тега/счётчика, которые строгий
    // типизированный читатель законно отверг бы (байт, превращённый, например, в недопустимый тег
    // OptionSet, дал бы отказ restore, а не прохождение).
    let (blob_off, blob_len) = object_blobs(&bytes, off)
        .into_iter()
        .max_by_key(|&(_, len)| len)
        .expect("repo has objects");
    let mut mutated = bytes.clone();
    let flip = blob_off + blob_len / 2; // interior of the largest object's flat payload
    mutated[flip] ^= 0x40;
    let mut r = IbinStream::new(&mutated[off..]);
    let repo = Repository::restore(&mut r, "MASCEV04", &reg).expect("restore mutated");
    let mut w = ObinStream::new();
    repo.store(&mut w, |cid| reg.info(cid).name.as_str());
    assert_ne!(
        w.as_bytes(),
        &bytes[off..off + consumed],
        "typed round-trip of a mutated blob must differ from the pristine original"
    );

    // (b) corrupt the first type-table class name -> restore must error (UnknownClass).
    let name_off = {
        // tag cstr + version(8) + num_classes(4), then the first class name begins.
        let mut rr = IbinStream::new(&bytes[off..]);
        rr.read_cstr().unwrap();
        rr.read_u32().unwrap();
        rr.read_u32().unwrap();
        rr.read_u32().unwrap();
        off + rr.tell()
    };
    let mut bad = bytes.clone();
    bad[name_off] = b'Z'; // "[Vis...]" -> "Zvis...]" : no such class
    let mut r2 = IbinStream::new(&bad[off..]);
    assert!(
        Repository::restore(&mut r2, "MASCEV04", &reg).is_err(),
        "an unknown class tag must make restore fail"
    );
}
