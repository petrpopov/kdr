//! Direct-call oracle replay: for each committed golden captured from the ORIGINAL mll_core.dll's
//! `io::vprintf` (driven under wine by `oracle/harness/direct_call/`), run OUR `printf::sprintf` on
//! the same `(fmt, args)` and require the formatted output to match. Goldens are committed, so this
//! runs on every build with no wine/VM. Regenerate with the harness under wine (see the oracle
//! README).
//!
//! Env-gated: if the golden file is absent (capture never run on this machine) the test prints SKIP
//! and returns — it never fails for a missing golden.
//!
//! Tolerance: ONLY the documented MSVCR110-vs-Rust float divergence on `%f/%e/%g` is tolerated
//! (half-away-from-even ties AND Windows' 3-digit exponent, e.g. `1.234568e+004`; see
//! oracle/KNOWN_DIVERGENCES.md). Every non-float case must match the original byte-for-byte.
use mll_core::printf::{sprintf, Arg};

fn parse_arg(v: &serde_json::Value) -> Arg {
    // {"i":N} | {"u":N} | {"f":X} | {"s":"..."}
    if let Some(n) = v.get("i") {
        Arg::I64(n.as_i64().expect("i arg must be an integer"))
    } else if let Some(n) = v.get("u") {
        Arg::U64(n.as_u64().expect("u arg must be an unsigned integer"))
    } else if let Some(n) = v.get("f") {
        Arg::F64(n.as_f64().expect("f arg must be a number"))
    } else {
        Arg::Str(
            v.get("s")
                .and_then(|s| s.as_str())
                .expect("arg must be one of i/u/f/s")
                .to_string(),
        )
    }
}

/// Tolerate the documented MSVCR110 float divergences on `%f/%e/%g` only: half-away-from-even tie
/// rounding, and Windows' minimum-3-digit exponent field. Integer/string/char conversions must be
/// exact.
///
/// This must find a real float CONVERSION specifier, not merely the letters f/e/E/g/G occurring
/// anywhere in `fmt` — a naive `contains` check would also (wrongly) tolerate mismatches in format
/// strings whose literal text just happens to contain those letters (e.g. "no args here" has an
/// 'e', "%d%% done" has an 'e' in "done") or unrelated conversions, which would silently mask real
/// bugs. Mirrors the specifier grammar
/// `sprintf` itself parses in `printf.rs`: `%`, flags `[-+ 0#]*`, width `[0-9*]*`, optional
/// precision `.[0-9*]*`, length mods `[hljztL]*`, then the conversion char.
fn is_float_divergence(fmt: &str) -> bool {
    let b = fmt.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'%' {
            i += 1;
            continue;
        }
        i += 1;
        if i < b.len() && b[i] == b'%' {
            // literal "%%" — not a conversion specifier
            i += 1;
            continue;
        }
        // flags
        while i < b.len() && matches!(b[i], b'-' | b'+' | b' ' | b'0' | b'#') {
            i += 1;
        }
        // width: digits or '*'
        while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'*') {
            i += 1;
        }
        // precision: '.' then digits or '*'
        if i < b.len() && b[i] == b'.' {
            i += 1;
            while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'*') {
                i += 1;
            }
        }
        // length modifiers
        while i < b.len() && matches!(b[i], b'h' | b'l' | b'L' | b'z' | b'j' | b't') {
            i += 1;
        }
        if i >= b.len() {
            break;
        }
        let conv = b[i];
        i += 1;
        if matches!(conv, b'f' | b'F' | b'e' | b'E' | b'g' | b'G') {
            return true;
        }
    }
    false
}

#[test]
fn printf_matches_original() {
    let path = "tests/golden/printf/cases.jsonl";
    let Ok(text) = std::fs::read_to_string(path) else {
        eprintln!("SKIP: {path} not captured (run oracle/harness/direct_call/capture_printf.sh under wine)");
        return;
    };
    let mut n = 0;
    let mut tolerated = 0;
    let mut fails = Vec::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let c: serde_json::Value = serde_json::from_str(line).unwrap_or_else(|e| {
            panic!("bad golden line ({e}): {line}");
        });
        let fmt = c["fmt"].as_str().expect("fmt");
        let args: Vec<Arg> = c["args"]
            .as_array()
            .expect("args array")
            .iter()
            .map(parse_arg)
            .collect();
        let expected = c["out"].as_str().expect("out");
        let got = sprintf(fmt, &args);
        n += 1;
        if got != expected {
            if is_float_divergence(fmt) {
                tolerated += 1;
            } else {
                fails.push(format!(
                    "fmt={fmt:?} args={} want={expected:?} got={got:?}",
                    c["args"]
                ));
            }
        }
    }
    assert!(
        n >= 40,
        "expected the committed printf golden corpus, got {n} cases"
    );
    assert!(
        fails.is_empty(),
        "{}/{} non-float printf outputs differ from the original DLL:\n{}",
        fails.len(),
        n,
        fails.join("\n")
    );
    eprintln!(
        "printf oracle: {n} cases matched the original mll_core.dll ({tolerated} float cases within \
         the documented %f/%e/%g tolerance)"
    );
}
