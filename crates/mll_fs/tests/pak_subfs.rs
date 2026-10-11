//! zip_sub_fs as a SubFs: case-insensitive (fs_path) lookup, central-directory iteration
//! order, and read-only write semantics.
use mll_fs::fs_path::FsPath;
use mll_fs::pak::PakReader;
use mll_fs::sub_fs::SubFs;

const PAK: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/testdata/enc_tiny.pak");

#[test]
fn subfs_read_iterate_readonly() {
    let pak = PakReader::open_file(PAK, "pw123").unwrap();
    // Use the SubFs (fs_path) interface explicitly — PakReader also has inherent exact-name
    // methods (read/file_exists/file_size by &str) that would otherwise take priority.
    let fs: &dyn SubFs = &pak;

    // fs_path-keyed read (case-insensitive): "F.TXT" -> stored "f.txt".
    assert!(fs.file_exists(&FsPath::new("F.TXT")));
    assert_eq!(fs.file_size(&FsPath::new("f.txt")), Some(13));
    assert_eq!(fs.read(&FsPath::new("F.txt")).unwrap(), b"hello mll_fs\n");
    assert!(!fs.is_dir(&FsPath::new("f.txt")));
    assert!(fs.system_readonly());

    // iteration = central-directory order (f.txt was added before big.txt).
    assert_eq!(fs.list(&FsPath::new("")), vec!["f.txt", "big.txt"]);

    // read-only: writes/deletes/mkdir all error.
    assert!(fs.write(&FsPath::new("x"), false).is_err());
    assert!(fs.make_dir(&FsPath::new("d")).is_err());
    assert!(fs.delete_file(&FsPath::new("f.txt")).is_err());
}

fn env_or(key: &str, dflt: &str) -> String {
    std::env::var(key)
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| dflt.to_string())
}

/// Пароль паков ремастера: из окружения, иначе из `Data/password.txt` самой игры (установка несёт его открытым текстом).
fn recon_password() -> String {
    let game = std::env::var("KDR_GAME_DIR")
        .unwrap_or_else(|_| "/Volumes/T7/Games/ParadiseCrackedRemaster".to_owned());
    std::fs::read_to_string(format!("{game}/Data/password.txt"))
        .map(|text| text.trim().to_owned())
        .unwrap_or_default()
}

#[test]
fn subfs_case_insensitive_read_on_real_pak() {
    // Real pak entries are MIXED-case ("Scripts/acts/ann.act") but fs_path lowercases —
    // this proves the case-insensitive lookup finds them, byte-exact.
    let pak_dir = env_or(
        "KDR_PAK_DIR",
        "/Volumes/T7/Games/ParadiseCrackedRemaster/Data",
    );
    let unp_dir = env_or(
        "KDR_UNPACKED_DIR",
        "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked",
    );
    let pw = env_or("KDR_PAK_PASSWORD", &recon_password());
    let pak_path = std::path::Path::new(&pak_dir).join("kdr_scripts.pak");
    let want_path = std::path::Path::new(&unp_dir).join("kdr_scripts/Scripts/acts/ann.act");
    if !pak_path.exists() || !want_path.exists() {
        eprintln!("skipped: paks unavailable");
        return;
    }
    let pak = PakReader::open_file(pak_path.to_str().unwrap(), &pw).unwrap();
    // query with normalized (lowercased) path — the stored name is mixed-case.
    let got = SubFs::read(&pak, &FsPath::new("Scripts/acts/ann.act")).unwrap();
    let want = std::fs::read(&want_path).unwrap();
    assert_eq!(
        got, want,
        "case-insensitive fs_path read must match Data_unpacked byte-for-byte"
    );
    // is_dir on a real directory prefix
    assert!(pak.is_dir(&FsPath::new("scripts/acts")));
    assert!(!pak.list(&FsPath::new("scripts/acts")).is_empty());
}
