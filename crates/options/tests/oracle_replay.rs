//! Differential-oracle replay: port of `Options/faithful/tests/oracle_replay_test.cpp`.
//!
//! For each case captured from the LIVE original `Options.exe` under
//! `Options/faithful/tests/golden/Options/{defaults,set_save}/`, drives our own [`Config`] the
//! same way the C++ oracle does and compares [`Config::render`] to the captured `expected.cfg`.
//!
//! There is no `load_save/` group in the real golden set (only in the harness's own
//! `_selftest/` fixtures, which are not oracle data and are intentionally not read here) — see
//! `Options/README.md`'s annotated tree.
//!
//! # The float-rounding tolerance, carried over unchanged
//!
//! `Config::render`'s comparison against `expected.cfg` is byte-for-byte, **except** that two
//! `key "value"` lines that differ are still accepted when both are a genuine float key (per
//! `schema.has_float`) and both values parse to the identical `f32`. This is not a blanket
//! escape hatch: an int/string mismatch, or a float mismatch that changes the stored bit
//! pattern, still fails the case. See
//! `Options/faithful/tests/golden/Options/KNOWN_DIVERGENCES.md` for why this exists at all
//! (`%f`'s last-digit rounding differs between the original's MSVCR110 and the host libc on a
//! handful of boundary values) and `Config::render`'s doc comment for the empirical finding that
//! Rust's `{:.6}` formatter rounds those same boundary values the SAME way glibc/macOS libc's
//! `printf` does — i.e. this port needs the exact same tolerance the C++ reconstruction needed,
//! not a third one.
use options::Config;
use std::path::{Path, PathBuf};

fn golden_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Options/faithful/tests/golden/Options")
}

/// Parse a `key "value"` line; `None` if it isn't that shape. Mirrors `parseKV` in the C++
/// oracle.
fn parse_kv(line: &str) -> Option<(&str, &str)> {
    let q1 = line.find('"')?;
    let q2 = line.rfind('"')?;
    if q2 <= q1 {
        return None;
    }
    let key = line[..q1].trim_end_matches([' ', '\t']);
    Some((key, &line[q1 + 1..q2]))
}

/// A value is float-shaped if it has a '.' and parses fully as `f32`.
fn as_float(v: &str) -> Option<f32> {
    if !v.contains('.') {
        return None;
    }
    v.parse::<f32>().ok()
}

fn cfg_equal(got: &str, want: &str, schema: &Config) -> bool {
    if got == want {
        return true;
    }
    let g: Vec<&str> = got.lines().collect();
    let w: Vec<&str> = want.lines().collect();
    if g.len() != w.len() {
        return false;
    }
    for (gl, wl) in g.iter().zip(w.iter()) {
        if gl == wl {
            continue;
        }
        let Some((gk, gv)) = parse_kv(gl) else {
            return false;
        };
        let Some((wk, wv)) = parse_kv(wl) else {
            return false;
        };
        if gk != wk {
            return false;
        }
        if schema.has_float(gk) {
            if let (Some(gf), Some(wf)) = (as_float(gv), as_float(wv)) {
                if gf == wf {
                    continue; // float-key formatting-only difference, same stored bit pattern
                }
            }
        }
        return false;
    }
    true
}

/// Apply `type key value` lines (`i`/`f`/`s`) onto `c`, mirroring the C++ harness's
/// `istringstream`-based split: the first whitespace-delimited token after the type char is the
/// key, and the rest of the line (with exactly one leading space stripped, if present) is the
/// value -- so string values keep any internal spaces. Returns `false`, printing each offending
/// line, if an `i`/`f` value doesn't parse (so one bad fixture line fails only its case, not the
/// whole run).
fn apply_values(c: &mut Config, values_path: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(values_path) else {
        return false;
    };
    let mut ok = true;
    for line in text.lines() {
        if line.len() < 3 {
            continue;
        }
        let kind = line.as_bytes()[0];
        let after_type = &line[2..];
        let key_end = after_type
            .find(char::is_whitespace)
            .unwrap_or(after_type.len());
        let key = &after_type[..key_end];
        let rest = after_type[key_end..]
            .strip_prefix(' ')
            .unwrap_or(&after_type[key_end..]);
        match kind {
            b'i' => match rest.parse::<i32>() {
                Ok(v) => c.set_int(key, v),
                Err(_) => {
                    eprintln!("BAD VALUE [{key}] {}: {line}", values_path.display());
                    ok = false;
                }
            },
            b'f' => match rest.parse::<f32>() {
                Ok(v) => c.set_float(key, v),
                Err(_) => {
                    eprintln!("BAD VALUE [{key}] {}: {line}", values_path.display());
                    ok = false;
                }
            },
            b's' => c.set_str(key, rest),
            _ => {}
        }
    }
    ok
}

fn sorted_subdirs(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    dirs
}

/// Compares `got` against `dir/expected.cfg`, updating the run tally. Free function rather than
/// a closure over the tally variables: this is called both from the per-case loops AND from the
/// "bad fixture line" early-out, and a `FnMut` closure capturing `cases`/`fails` can't also be
/// read directly at those other call sites in the same scope.
fn check(
    op: &str,
    dir: &Path,
    got: &str,
    schema: &Config,
    cases: &mut usize,
    fails: &mut usize,
    float_tolerated: &mut Vec<String>,
) {
    *cases += 1;
    let want = std::fs::read_to_string(dir.join("expected.cfg")).unwrap_or_default();
    if got == want {
        return;
    }
    if cfg_equal(got, &want, schema) {
        float_tolerated.push(format!(
            "{op}/{}",
            dir.file_name().unwrap().to_string_lossy()
        ));
        return;
    }
    *fails += 1;
    eprintln!(
        "MISMATCH [{op}] {}\n  expected:\n{want}\n  actual:\n{got}",
        dir.display()
    );
}

#[test]
fn replay_all_golden_cases() {
    let root = golden_root();
    if !root.is_dir() {
        eprintln!(
            "no golden dir at {} -- skipped (Options/ recon data not checked out)",
            root.display()
        );
        return;
    }

    let mut schema = Config::new();
    schema.load_defaults();

    let mut cases = 0usize;
    let mut fails = 0usize;
    let mut float_tolerated: Vec<String> = Vec::new();

    for dir in sorted_subdirs(&root.join("defaults")) {
        let mut c = Config::new();
        c.load_defaults();
        check(
            "defaults",
            &dir,
            &c.render(),
            &schema,
            &mut cases,
            &mut fails,
            &mut float_tolerated,
        );
    }

    for dir in sorted_subdirs(&root.join("set_save")) {
        let mut c = Config::new();
        c.load_defaults();
        if !apply_values(&mut c, &dir.join("input.values")) {
            cases += 1;
            fails += 1;
            continue;
        }
        check(
            "set_save",
            &dir,
            &c.render(),
            &schema,
            &mut cases,
            &mut fails,
            &mut float_tolerated,
        );
    }

    eprintln!(
        "oracle replay: {cases} cases, {fails} mismatches, {} accepted only via the float-rounding tolerance: {float_tolerated:?}",
        float_tolerated.len()
    );
    assert!(cases > 0, "golden root {} held zero cases", root.display());
    assert_eq!(
        fails, 0,
        "{fails} of {cases} replay cases mismatched -- see stderr above"
    );
}
