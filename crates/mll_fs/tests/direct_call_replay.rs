//! Direct-call oracle replay: for each committed golden captured from the ORIGINAL mll_fs.dll
//! (fs_path normalization, `oracle/harness/direct_call/`), run OUR FsPath on the same input and
//! require the normalized output to match. Goldens are committed, so this runs on every build
//! with no wine/VM. Regenerate goldens with the harness under wine (see the oracle README).
use mll_fs::hdd::HddSubFs;
use mll_fs::pak::PakReader;
use mll_fs::sub_fs::SubFs;
use mll_fs::{FsPath, Mask};
use std::collections::BTreeSet;
use std::time::{Duration, UNIX_EPOCH};

const GOLDEN: &str = include_str!("golden/fs_path/norm.jsonl");
const MASK_GOLDEN: &str = include_str!("golden/mask/match.jsonl");
const ZIP_GOLDEN: &str = include_str!("golden/zip/meta.jsonl");
const HDD_GOLDEN: &str = include_str!("golden/hdd/meta.jsonl");

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            if let Some(n) = it.next() {
                out.push(n);
            }
        } else {
            out.push(c);
        }
    }
    out
}

// Parse one `{"input":"...","norm":"..."}` golden line.
fn parse(line: &str) -> Option<(String, String)> {
    let body = line
        .trim()
        .strip_prefix("{\"input\":\"")?
        .strip_suffix("\"}")?;
    let (a, b) = body.split_once("\",\"norm\":\"")?;
    Some((unescape(a), unescape(b)))
}

#[test]
fn fs_path_matches_original_dll() {
    let mut cases = 0;
    let mut fails = 0;
    for line in GOLDEN.lines().filter(|l| !l.trim().is_empty()) {
        let (input, want) = parse(line).unwrap_or_else(|| panic!("bad golden line: {line}"));
        let got = FsPath::new(&input).to_str();
        cases += 1;
        if got != want {
            eprintln!("MISMATCH input={input:?}: ours={got:?} original={want:?}");
            fails += 1;
        }
    }
    assert!(
        cases >= 10,
        "expected the committed golden corpus, got {cases} cases"
    );
    assert_eq!(
        fails, 0,
        "{fails}/{cases} fs_path normalizations differ from the original DLL"
    );
}

// Parse one `{"mask":"...","name":"...","match":true|false}` golden line.
fn parse_mask(line: &str) -> Option<(String, String, bool)> {
    let body = line.trim().strip_prefix("{\"mask\":\"")?;
    let (mask, rest) = body.split_once("\",\"name\":\"")?;
    let (name, rest) = rest.split_once("\",\"match\":")?;
    let matched = match rest.strip_suffix('}')? {
        "true" => true,
        "false" => false,
        _ => return None,
    };
    Some((unescape(mask), unescape(name), matched))
}

// Наш `Mask::matches` обязан совпасть с `mask_regex::is_valid(name)` ОРИГИНАЛА («подходит ли <name>
// под DOS-маску <mask>») на каждом корректном золоте из оригинальной DLL; вырожденные маски, на
// которых boost regex оригинала бросает исключение (пустая или с '(' / ')'), исключены из корпуса и
// описаны в оракле.
#[test]
fn mask_matches_original_dll() {
    let mut cases = 0;
    let mut fails = 0;
    for line in MASK_GOLDEN.lines().filter(|l| !l.trim().is_empty()) {
        let (mask, name, want) =
            parse_mask(line).unwrap_or_else(|| panic!("bad mask golden line: {line}"));
        let got = Mask::new(&mask).matches(&name);
        cases += 1;
        if got != want {
            eprintln!("MISMATCH mask={mask:?} name={name:?}: ours={got} original={want}");
            fails += 1;
        }
    }
    assert!(
        cases >= 40,
        "expected the committed mask golden corpus, got {cases} cases"
    );
    assert_eq!(
        fails, 0,
        "{fails}/{cases} mask matches differ from the original DLL"
    );
}

struct ZipGolden {
    path: String,
    exists: bool,
    size: u64,
    is_dir: bool,
    date: i64,
}

// Parse one `{"path":"..","exists":..,"size":N,"is_dir":..,"date":N}` golden line.
fn parse_zip(line: &str) -> Option<ZipGolden> {
    let body = line.trim().strip_prefix("{\"path\":\"")?;
    let (path, rest) = body.split_once("\",\"exists\":")?;
    let (exists, rest) = rest.split_once(",\"size\":")?;
    let (size, rest) = rest.split_once(",\"is_dir\":")?;
    let (is_dir, rest) = rest.split_once(",\"date\":")?;
    let date = rest.strip_suffix('}')?;
    Some(ZipGolden {
        path: unescape(path),
        exists: exists == "true",
        size: size.parse().ok()?,
        is_dir: is_dir == "true",
        date: date.parse().ok()?,
    })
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

// Наш zip_sub_fs (PakReader как SubFs) обязан воспроизвести file_exists / file_size / is_dir
// ОРИГИНАЛА на каждом золотом пути (с настоящего kdr_scripts.pak); привязано к наличию pak. `date`
// отдельно: оригинал трактует DOS-дату/время записи как ЛОКАЛЬНОЕ, поэтому его значение = наше
// детерминированное UTC минус целое смещение пояса: проверяется именно это (`our_date -
// original_date` — целое смещение пояса, кратное 900 с, |·| <= 14 ч), а не равенство, зависящее от
// TZ хоста.
#[test]
fn zip_metadata_matches_original_dll() {
    let pak_dir = env_or(
        "KDR_PAK_DIR",
        "/Volumes/T7/Games/ParadiseCrackedRemaster/Data",
    );
    let pw = env_or("KDR_PAK_PASSWORD", &recon_password());
    let pak_path = std::path::Path::new(&pak_dir).join("kdr_scripts.pak");
    if !pak_path.exists() {
        eprintln!("skipped: pak unavailable ({})", pak_path.display());
        return; // env-gated skip
    }
    let pak = PakReader::open_file(pak_path.to_str().unwrap(), &pw).unwrap();

    let mut cases = 0;
    let mut date_offsets = BTreeSet::new();
    for line in ZIP_GOLDEN.lines().filter(|l| !l.trim().is_empty()) {
        let g = parse_zip(line).unwrap_or_else(|| panic!("bad zip golden line: {line}"));
        let p = FsPath::new(&g.path);
        cases += 1;
        assert_eq!(
            SubFs::file_exists(&pak, &p),
            g.exists,
            "file_exists({:?})",
            g.path
        );
        assert_eq!(
            SubFs::file_size(&pak, &p).unwrap_or(0),
            g.size,
            "file_size({:?})",
            g.path
        );
        assert_eq!(SubFs::is_dir(&pak, &p), g.is_dir, "is_dir({:?})", g.path);
        if g.exists {
            date_offsets.insert(SubFs::date(&pak, &p) - g.date);
        }
    }
    assert!(
        cases >= 15,
        "expected the committed zip golden corpus, got {cases}"
    );

    // Every offset must be a valid whole timezone offset; a single fixed-offset capture yields one.
    for &off in &date_offsets {
        assert!(
            off.abs() <= 14 * 3600 && off % 900 == 0,
            "date offset {off}s is not a valid timezone offset — our date() no longer matches the \
             original's local-time interpretation"
        );
    }
    assert!(
        date_offsets.len() <= 2, // allow at most a DST split
        "date offsets not uniform across entries: {date_offsets:?}"
    );
    eprintln!(
        "zip oracle: {cases} paths matched (exists/size/is_dir exact); date offset(s) {:?}s \
         (original=local-time, ours=UTC)",
        date_offsets
    );
}

// Write `data` to `path`, then pin its mtime to a fixed unix time (so `date()` is reproducible).
fn write_with_mtime(path: &std::path::Path, data: &[u8], secs: u64) {
    std::fs::write(path, data).unwrap();
    let f = std::fs::OpenOptions::new().write(true).open(path).unwrap();
    f.set_modified(UNIX_EPOCH + Duration::from_secs(secs))
        .unwrap();
}

// Наш hdd_sub_fs (HddSubFs) обязан воспроизвести file_exists / file_size / is_dir / date ОРИГИНАЛА.
// Герметично: перестраивается то же дерево, с которого снято золото (те же размеры содержимого, те
// же фиксированные mtime, `capture_hdd.sh`). В отличие от zip, hdd `date` — сырой unix mtime БЕЗ
// пояса, даты файлов сравниваются ТОЧНО; mtime каталогов std переносимо не ставит — `date`
// каталогов не сравнивается; несуществующие пути — только exists==false (size/date оригинала там
// неопределены).
#[test]
fn hdd_metadata_matches_original_dll() {
    let root = std::env::temp_dir().join(format!("mllfs_hdd_oracle_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("sub")).unwrap();
    write_with_mtime(&root.join("file.txt"), b"hello hdd\n", 1_000_000_000);
    write_with_mtime(&root.join("sub/inner.txt"), b"inner\n", 1_200_000_000);

    let fs = HddSubFs::new(root.to_str().unwrap());
    let mut cases = 0;
    for line in HDD_GOLDEN.lines().filter(|l| !l.trim().is_empty()) {
        let g = parse_zip(line).unwrap_or_else(|| panic!("bad hdd golden line: {line}"));
        let p = FsPath::new(&g.path);
        cases += 1;
        assert_eq!(fs.file_exists(&p), g.exists, "file_exists({:?})", g.path);
        assert_eq!(
            fs.file_size(&p).unwrap_or(0),
            g.size,
            "file_size({:?})",
            g.path
        );
        assert_eq!(fs.is_dir(&p), g.is_dir, "is_dir({:?})", g.path);
        if g.exists && !g.is_dir {
            assert_eq!(
                fs.date(&p),
                g.date,
                "date({:?}) must equal the file's mtime",
                g.path
            );
        }
    }
    assert!(
        cases >= 8,
        "expected the committed hdd golden corpus, got {cases}"
    );
    let _ = std::fs::remove_dir_all(&root);
    eprintln!("hdd oracle: {cases} paths matched (exists/size/is_dir + exact file dates)");
}
