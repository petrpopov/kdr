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

// CP1251 0x80..0xFF -> Unicode code point. Hand-written (no encoding crate is allowed): this is
// the standard CP1251 upper half, the same 128-entry table as `mod_scan.cpp`'s `kCp1251`.
#[rustfmt::skip]
const CP1251_HIGH: [u32; 128] = [
    0x0402, 0x0403, 0x201A, 0x0453, 0x201E, 0x2026, 0x2020, 0x2021,
    0x20AC, 0x2030, 0x0409, 0x2039, 0x040A, 0x040C, 0x040B, 0x040F,
    0x0452, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014,
    0xFFFD, 0x2122, 0x0459, 0x203A, 0x045A, 0x045C, 0x045B, 0x045F,
    0x00A0, 0x040E, 0x045E, 0x0408, 0x00A4, 0x0490, 0x00A6, 0x00A7,
    0x0401, 0x00A9, 0x0404, 0x00AB, 0x00AC, 0x00AD, 0x00AE, 0x0407,
    0x00B0, 0x00B1, 0x0406, 0x0456, 0x0491, 0x00B5, 0x00B6, 0x00B7,
    0x0451, 0x2116, 0x0454, 0x00BB, 0x0458, 0x0405, 0x0455, 0x0457,
    0x0410, 0x0411, 0x0412, 0x0413, 0x0414, 0x0415, 0x0416, 0x0417,
    0x0418, 0x0419, 0x041A, 0x041B, 0x041C, 0x041D, 0x041E, 0x041F,
    0x0420, 0x0421, 0x0422, 0x0423, 0x0424, 0x0425, 0x0426, 0x0427,
    0x0428, 0x0429, 0x042A, 0x042B, 0x042C, 0x042D, 0x042E, 0x042F,
    0x0430, 0x0431, 0x0432, 0x0433, 0x0434, 0x0435, 0x0436, 0x0437,
    0x0438, 0x0439, 0x043A, 0x043B, 0x043C, 0x043D, 0x043E, 0x043F,
    0x0440, 0x0441, 0x0442, 0x0443, 0x0444, 0x0445, 0x0446, 0x0447,
    0x0448, 0x0449, 0x044A, 0x044B, 0x044C, 0x044D, 0x044E, 0x044F,
];

/// Decode a CP1251 byte string to UTF-8. An unmapped byte (`0xFFFD` in the table, byte `0x98`)
/// decodes to U+FFFD, same as the C++ table.
fn cp1251_to_utf8(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    for &b in bytes {
        let cp = if b < 0x80 {
            u32::from(b)
        } else {
            CP1251_HIGH[usize::from(b - 0x80)]
        };
        out.push(char::from_u32(cp).unwrap_or('\u{FFFD}'));
    }
    out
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
