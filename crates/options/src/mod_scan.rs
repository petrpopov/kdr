//! Scans `<baseDir>/Mods/*` for subfolders with an `info.txt` (`key = "value"`, CP1251-encoded
//! values), decoding to UTF-8. Ported from the former C++ reconstruction
//! (`mod_scan.{hpp,cpp}`, removed), a reconstruction of `ModPageDlg`'s scan (`sub_408380` @ `0x408380`).
use std::path::Path;

/// One entry in the mods list. All text is UTF-8.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModInfo {
    /// Folder name, stored into `game.mod`; empty string = "no mod".
    pub dir: String,
    /// Display name from `info.txt` (falls back to the folder name).
    pub name: String,
    pub author: String,
    pub desc: String,
}

/// Decode a CP1251 byte string to UTF-8. The one byte CP1251 leaves unassigned (`0x98`) decodes
/// to U+FFFD, same as the C++ table of `mod_scan.cpp` (`mll_core` keeps it as U+0098).
fn cp1251_to_utf8(bytes: &[u8]) -> String {
    mll_core::text::decode_cp1251(bytes).replace('\u{98}', "\u{FFFD}")
}

/// Parse `info.txt` lines of the form `key = "value"` (spaces/`=` optional between key and
/// quote) into `m`. Mirrors `parseInfo` in `mod_scan.cpp`: only `name`/`author`/`desc` keys are
/// recognised, and the key/quote scan runs over raw bytes so a CP1251 value never gets
/// misinterpreted as UTF-8 continuation bytes mid-scan.
fn parse_info(path: &Path, m: &mut ModInfo) {
    let Ok(buf) = std::fs::read(path) else {
        return;
    };
    let n = buf.len();
    let mut i = 0usize;
    while i < n {
        while i < n && matches!(buf[i], b' ' | b'\t' | b'\r' | b'\n') {
            i += 1;
        }
        let key_start = i;
        while i < n && (buf[i].is_ascii_alphabetic() || buf[i] == b'_') {
            i += 1;
        }
        let key_end = i;
        while i < n && buf[i] != b'"' && buf[i] != b'\n' {
            i += 1; // skip '=' and spaces
        }
        if i >= n || buf[i] != b'"' {
            while i < n && buf[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        i += 1; // opening quote
        let val_start = i;
        while i < n && buf[i] != b'"' {
            i += 1;
        }
        let val = cp1251_to_utf8(&buf[val_start..i]);
        if i < n {
            i += 1; // closing quote
        }
        match &buf[key_start..key_end] {
            b"name" => m.name = val,
            b"author" => m.author = val,
            b"desc" => m.desc = val,
            _ => {}
        }
    }
}

fn find_info(dir: &Path) -> Option<std::path::PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .find(|e| {
            e.file_name()
                .to_str()
                .is_some_and(|n| n.eq_ignore_ascii_case("info.txt"))
                && e.path().is_file()
        })
        .map(|e| e.path())
}

/// Scan `<base_dir>/Mods/*` for subfolders with an `info.txt`. Always returns a leading
/// "no mod" entry first, so index `0` is always a valid "vanilla" selection.
#[must_use]
pub fn scan_mods(base_dir: &str) -> Vec<ModInfo> {
    let mut mods = vec![ModInfo {
        dir: String::new(),
        // {ДИЗ} label string `<нет>` @0x40d758, xref @0x408449 inside the mod scan (sub_408380).
        name: "<нет>".to_string(),
        author: String::new(),
        desc: String::new(),
    }];

    let root = Path::new(base_dir).join("Mods");
    let Ok(entries) = std::fs::read_dir(&root) else {
        return mods;
    };
    let mut dirs: Vec<_> = entries
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .collect();
    // Deterministic order (FindFirstFile returns sorted on NTFS; match it).
    dirs.sort_by_key(std::fs::DirEntry::file_name);

    for entry in dirs {
        let dir = entry.file_name().to_string_lossy().into_owned();
        let mut m = ModInfo {
            dir: dir.clone(),
            name: String::new(),
            author: String::new(),
            desc: String::new(),
        };
        // `info.txt` ищется без учёта регистра (оригинал на Windows); папка без файла или без `name` — не мод и в список не попадает.
        let Some(info) = find_info(&entry.path()) else {
            continue;
        };
        parse_info(&info, &mut m);
        if m.name.is_empty() {
            continue;
        }
        mods.push(m);
    }
    mods
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_the_cyrillic_upper_half() {
        // 0xD0=Р,0xE0=а,0xE9=й -- spot-check against the well-known CP1251 table rather than
        // trusting the constant we just transcribed.
        assert_eq!(cp1251_to_utf8(&[0xD0, 0xE0, 0xE9]), "Рай");
    }

    #[test]
    fn scan_of_a_missing_directory_still_yields_the_leading_entry() {
        let mods = scan_mods("/nonexistent/kdrport-options-test-path");
        assert_eq!(mods.len(), 1);
        assert!(mods[0].dir.is_empty());
        // {ДИЗ} the original's leading label is `<нет>` (@0x40d758, xref @0x408449).
        assert_eq!(mods[0].name, "<нет>");
    }

    #[test]
    fn scan_reads_info_in_any_case_and_skips_folders_without_a_name() {
        let root = std::env::temp_dir().join(format!("kdr-modscan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let mods_dir = root.join("Mods");
        std::fs::create_dir_all(mods_dir.join("vz_grenades")).unwrap();
        std::fs::create_dir_all(mods_dir.join("noinfo")).unwrap();
        std::fs::create_dir_all(mods_dir.join("noname")).unwrap();
        // как в поставке: `name="..."` без пробелов, значение в CP1251
        let mut info = b"name=\"".to_vec();
        info.extend_from_slice(&[0xC3, 0xF0, 0xE0]); // Гра
        info.extend_from_slice(b"\"\nauthor = \"Paradise team\"\n");
        std::fs::write(mods_dir.join("vz_grenades").join("INFO.TXT"), info).unwrap();
        std::fs::write(
            mods_dir.join("noname").join("info.txt"),
            b"author = \"x\"\n",
        )
        .unwrap();
        let mods = scan_mods(&root.to_string_lossy());
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(mods.len(), 2);
        assert_eq!(mods[1].dir, "vz_grenades");
        assert_eq!(mods[1].name, "Гра");
        assert_eq!(mods[1].author, "Paradise team");
    }
}
