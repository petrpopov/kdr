//! PRIMARY differential oracle (byte-exact ground truth): read every non-dir entry of a
//! real .pak with our PakReader and byte-compare to Data_unpacked/<pak>/<entry>.
//! Env-gated so the suite stays green where the game isn't mounted.
//!
//! One documented exception: `Scripts/levels.txt` — see `LEVELS_TXT` below.
use mll_fs::crc32::crc32;
use mll_fs::pak::PakReader;
use std::path::PathBuf;

fn env_or(key: &str, dflt: &str) -> String {
    std::env::var(key)
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| dflt.to_string())
}

/// Documented disk exception (audit 28.09, §E/mll_fs —
/// `docs/archive/audit/2026-09-28-port-vs-original-audit.md`): the `Scripts/levels.txt`
/// stored in kdr_scripts.pak is self-consistent (13206 B; CRC verified against an
/// independent ZipCrypto+inflate implementation), while the unpacked disk copy is
/// 13411 B and differs by EXACTLY ONE extra line `h_sandbox` — a deliberate
/// remaster/port dev delta adding the sandbox level (h_sandbox.mllev ships in the
/// data). The port reads the pak correctly; the disk copy is the non-canonical side.
/// For this one entry the PAK is the reference and the disk copy must equal
/// "pak + that single line" — anything else still fails this oracle. Every other
/// entry keeps the plain byte-compare against the disk copy.
const LEVELS_TXT: &str = "Scripts/levels.txt";
/// Canonical pak content of `Scripts/levels.txt`: size and CRC-32 computed by an
/// independent implementation (python zipfile + zlib), NOT by this crate — so the
/// anchor does not fold back onto the code under test.
const LEVELS_TXT_PAK_SIZE: usize = 13206;
const LEVELS_TXT_PAK_CRC32: u32 = 0x97D7_8BE0;

fn split_lines(bytes: &[u8]) -> Vec<&[u8]> {
    bytes.split_inclusive(|b| *b == b'\n').collect()
}

/// `Scripts/levels.txt`: (1) anchor the reader's output to the baked canonical pak
/// content, (2) require the disk copy to be exactly "pak + one `h_sandbox` line".
fn check_levels_txt(pak_bytes: &[u8], disk_bytes: &[u8]) -> Result<(), String> {
    let got_len = pak_bytes.len();
    let got_crc = crc32(pak_bytes);
    if got_len != LEVELS_TXT_PAK_SIZE || got_crc != LEVELS_TXT_PAK_CRC32 {
        return Err(format!(
            "pak content is no longer canonical: got {got_len} B crc {got_crc:08x}, \
             want {LEVELS_TXT_PAK_SIZE} B crc {LEVELS_TXT_PAK_CRC32:08x} (audit 28.09 §E)"
        ));
    }
    let disk_lines = split_lines(disk_bytes);
    let mut sandbox: Vec<usize> = Vec::new();
    for (i, l) in disk_lines.iter().enumerate() {
        let l: &[u8] = l;
        if l.split(u8::is_ascii_whitespace).next() == Some("h_sandbox".as_bytes()) {
            sandbox.push(i);
        }
    }
    if sandbox.len() != 1 {
        return Err(format!(
            "disk delta is not the documented single h_sandbox line: {} such lines in {} B disk copy",
            sandbox.len(),
            disk_bytes.len()
        ));
    }
    let mut remaining = disk_lines;
    remaining.remove(sandbox[0]);
    let pak_lines = split_lines(pak_bytes);
    if remaining != pak_lines {
        let off = remaining
            .iter()
            .zip(&pak_lines)
            .position(|(a, b)| a != b)
            .unwrap_or(remaining.len().min(pak_lines.len()));
        return Err(format!(
            "disk differs from pak beyond the h_sandbox line: first divergent line {off}, \
             disk-minus-delta {} lines vs pak {} lines",
            remaining.len(),
            pak_lines.len()
        ));
    }
    Ok(())
}

#[test]
fn kdr_scripts_byte_exact() {
    let pak_dir = env_or(
        "KDR_PAK_DIR",
        "/Volumes/T7/Games/ParadiseCrackedRemaster/Data",
    );
    let unp_dir = env_or(
        "KDR_UNPACKED_DIR",
        "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked",
    );
    let pw = env_or("KDR_PAK_PASSWORD", "[removed]*******************");

    let pak = PathBuf::from(&pak_dir).join("kdr_scripts.pak");
    let root = PathBuf::from(&unp_dir).join("kdr_scripts");
    if !pak.exists() || !root.is_dir() {
        eprintln!(
            "skipped: paks unavailable ({}, {})",
            pak.display(),
            root.display()
        );
        return; // env-gated skip: absent game data is not a failure
    }

    let reader = PakReader::open_file(pak.to_str().unwrap(), &pw).unwrap();
    let mut checked = 0usize;
    let mut fails = 0usize;
    for e in reader.entries() {
        if e.is_dir() {
            continue;
        }
        checked += 1;
        let got = match reader.read(&e.name) {
            Ok(b) => b,
            Err(err) => {
                eprintln!("READ-FAIL {}: {err}", e.name);
                fails += 1;
                continue;
            }
        };
        let want_path = root.join(&e.name);
        if !want_path.exists() {
            eprintln!("MISSING unpacked: {}", e.name);
            fails += 1;
            continue;
        }
        let want = std::fs::read(&want_path).unwrap();
        if e.name == LEVELS_TXT {
            // Documented exception: the pak is the canonical reference for this file,
            // the disk copy may carry exactly the one h_sandbox dev-delta line.
            if let Err(msg) = check_levels_txt(&got, &want) {
                eprintln!("MISMATCH {LEVELS_TXT}: {msg}");
                fails += 1;
            }
            continue;
        }
        if got != want {
            let off = got
                .iter()
                .zip(&want)
                .position(|(a, b)| a != b)
                .unwrap_or(got.len().min(want.len()));
            eprintln!(
                "MISMATCH {}: got {} B want {} B, first diff @ {off}",
                e.name,
                got.len(),
                want.len()
            );
            fails += 1;
        }
    }
    eprintln!(
        "data_unpacked oracle: {}/{} entries matched",
        checked - fails,
        checked
    );
    assert_eq!(fails, 0, "{fails} mismatches");
    assert!(checked > 0, "no entries checked");
}
