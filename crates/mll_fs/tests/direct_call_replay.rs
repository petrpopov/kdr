//! Direct-call oracle replay: for each committed golden captured from the ORIGINAL mll_fs.dll
//! (fs_path normalization, `oracle/harness/direct_call/`), run OUR FsPath on the same input and
//! require the normalized output to match. Goldens are committed, so this runs on every build
//! with no wine/VM. Regenerate goldens with the harness under wine (see the oracle README).
use mll_fs::{FsPath, Mask};

const GOLDEN: &str = include_str!("golden/fs_path/norm.jsonl");
const MASK_GOLDEN: &str = include_str!("golden/mask/match.jsonl");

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

// Our `Mask::matches` must agree with the ORIGINAL mask_regex::is_valid(name) — i.e. "does
// <name> match DOS-mask <mask>" — on every well-defined golden captured from the original DLL.
// (Degenerate masks that make the original's boost regex throw — empty, or containing '(' / ')'
// — are excluded from the corpus and documented in the oracle's KNOWN_DIVERGENCES.md.)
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
