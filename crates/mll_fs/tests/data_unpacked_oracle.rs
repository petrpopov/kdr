//! PRIMARY differential oracle (byte-exact ground truth): read every non-dir entry of a
//! real .pak with our PakReader and byte-compare to Data_unpacked/<pak>/<entry>.
//! Env-gated so the suite stays green where the game isn't mounted.
use mll_fs::pak::PakReader;
use std::path::PathBuf;

fn env_or(key: &str, dflt: &str) -> String {
    std::env::var(key)
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| dflt.to_string())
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
