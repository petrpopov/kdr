//! Direct-call oracle replay: for each committed golden captured from the ORIGINAL mll_fs.dll
//! (fs_path normalization, `oracle/harness/direct_call/`), run OUR FsPath on the same input and
//! require the normalized output to match. Goldens are committed, so this runs on every build
//! with no wine/VM. Regenerate goldens with the harness under wine (see the oracle README).
use mll_fs::FsPath;

const GOLDEN: &str = include_str!("golden/fs_path/norm.jsonl");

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
