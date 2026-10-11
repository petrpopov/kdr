//! `PakReader::open_lazy`: the file-backed reader must be observationally identical to the
//! slurping `open_file` — same entries, same bytes — while touching only the archive tail at
//! open time. This is what the kdgame VFS mounts (the shipped set is ~2.1 GiB and cannot be
//! held as in-memory images).
use mll_fs::pak::PakReader;
use std::io::Write;

const PAK: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/testdata/enc_tiny.pak");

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

fn shipped_pak_dir() -> std::path::PathBuf {
    std::path::PathBuf::from(env_or(
        "KDR_PAK_DIR",
        "/Volumes/T7/Games/ParadiseCrackedRemaster/Data",
    ))
}

/// A minimal STORED (method 0, unencrypted) zip, written by hand: local headers + data +
/// central directory + EOCD. `PakReader` accepts it (CRC-32 verified per entry) without any
/// password-dependent path being required.
fn stored_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    fn crc_of(data: &[u8]) -> u32 {
        // The crate's own CRC-32 — using it here keeps the test self-consistent with the
        // reader's verifier rather than reimplementing the table.
        mll_fs::crc32::crc32(data)
    }
    let mut out = Vec::new();
    let mut central = Vec::new();
    let mut offsets = Vec::new();
    for (name, data) in entries {
        offsets.push(out.len() as u32);
        let crc = crc_of(data);
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes()); // local sig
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

fn write_temp(name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("mllfs-lazy-{}-{name}", std::process::id()));
    std::fs::write(&path, bytes).unwrap();
    path
}

/// On a synthetic stored archive the lazy reader returns exactly what the slurping reader
/// returns, for every entry, including the directory-listing order.
#[test]
fn lazy_reader_matches_slurping_reader_on_a_stored_archive() {
    let image = stored_zip(&[
        ("Scripts/a.txt", b"alpha\n".as_slice()),
        ("Scripts/b.txt", b"beta with more bytes\n".as_slice()),
        ("c.bin", &[0u8, 1, 2, 3, 255, 254]),
    ]);
    let slurped = PakReader::new(image.clone(), "").unwrap();
    let path = write_temp("synthetic.pak", &image);
    let lazy = PakReader::open_lazy(path.to_str().unwrap(), "").unwrap();

    assert_eq!(slurped.entries().len(), lazy.entries().len());
    for (a, b) in slurped.entries().iter().zip(lazy.entries()) {
        assert_eq!(a.name, b.name);
        assert_eq!(a.crc32, b.crc32);
        assert_eq!(a.comp_size, b.comp_size);
        assert_eq!(a.local_header_offset, b.local_header_offset);
        assert_eq!(slurped.read(&a.name).unwrap(), lazy.read(&b.name).unwrap());
    }
    assert_eq!(lazy.read("Scripts/a.txt").unwrap(), b"alpha\n");
    // Case-insensitive lookup is the fs_path (SubFs) interface; the inherent `read(&str)` is
    // exact-name by design (the direct-call oracle's byte-exact path) and would take priority
    // over the trait method on a concrete `PakReader` — hence the trait object.
    let fs: &dyn mll_fs::sub_fs::SubFs = &lazy;
    assert_eq!(
        fs.read(&mll_fs::fs_path::FsPath::new("scripts/A.TXT"))
            .unwrap(),
        b"alpha\n"
    );
    std::fs::remove_file(path).unwrap();
}

/// The tiny encrypted fixture: the lazy path must also serve ZipCrypto + deflate entries
/// byte-identically (the whole point is that only the STORAGE differs, never the read).
#[test]
fn lazy_reader_serves_the_encrypted_fixture_byte_identically() {
    let slurped = PakReader::open_file(PAK, "pw123").unwrap();
    let lazy = PakReader::open_lazy(PAK, "pw123").unwrap();
    for entry in slurped.entries() {
        if entry.is_dir() {
            continue;
        }
        assert_eq!(
            slurped.read(&entry.name).unwrap(),
            lazy.read(&entry.name).unwrap(),
            "entry {} diverged between backings",
            entry.name
        );
    }
}

/// The shipped 8-pak set, sampled: every entry of the small scripts pak plus an evenly spread
/// sample of the big ones, each read through BOTH backings and compared. Skips silently when
/// the game volume is not mounted (the crate's corpus-test convention).
#[test]
fn lazy_reader_matches_slurping_reader_on_shipped_paks_sampled() {
    let dir = shipped_pak_dir();
    if !dir.is_dir() {
        eprintln!("skip: shipped paks unavailable at {}", dir.display());
        return;
    }
    let password = env_or("KDR_PAK_PASSWORD", &recon_password());
    let password = password.as_str();
    let mut paks: Vec<_> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("pak"))
        })
        .collect();
    paks.sort();
    assert!(!paks.is_empty(), "no paks under {}", dir.display());
    for pak_path in paks {
        let slurped = PakReader::open_file(pak_path.to_str().unwrap(), password)
            .unwrap_or_else(|e| panic!("{}: {e}", pak_path.display()));
        let lazy = PakReader::open_lazy(pak_path.to_str().unwrap(), password)
            .unwrap_or_else(|e| panic!("{}: {e}", pak_path.display()));
        let entries: Vec<_> = slurped.entries().to_vec();
        // Full pass on small archives; every 61st entry (an odd stride, so any fixed set of
        // names is not silently aligned out) on the multi-hundred-megabyte ones.
        let full = slurped.entries().len() <= 2_000;
        for (i, entry) in entries.iter().enumerate() {
            if entry.is_dir() || (!full && i % 61 != 0) {
                continue;
            }
            assert_eq!(
                slurped.read(&entry.name).unwrap(),
                lazy.read(&entry.name).unwrap(),
                "{}: entry {} diverged between backings",
                pak_path.display(),
                entry.name
            );
        }
    }
}
