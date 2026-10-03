//! Дифференциальный оракл-реплей (порт `Options/faithful/tests/oracle_replay_test.cpp`): для
//! каждого случая, снятого с ЖИВОГО оригинального `Options.exe` в
//! `Options/faithful/tests/golden/Options/{defaults,set_save}/`, наш [`Config`] ведётся так же, как
//! C++-оракл, и [`Config::render`] сравнивается с `expected.cfg`. Группы `load_save/` в настоящем
//! золоте нет (только в собственных `_selftest/` харнесса — не данные оракла, не читаются; см.
//! аннотированное дерево `Options/README.md`). # Допуск округления float, перенесён без изменений:
//! сравнение `Config::render` с `expected.cfg` побайтово, **кроме** двух различающихся строк `key
//! "value"`, где оба — настоящий float-ключ (`schema.has_float`) и значения парсятся в ОДИН `f32`;
//! не общая лазейка — несовпадение int/string или float с другим битовым узором всё равно падает.
//! Лазейка нужна: последняя цифра `%f` у MSVCR110 оригинала и libc хоста расходится на нескольких
//! граничных значениях, а Rust `{:.6}` округляет те же значения ТАК ЖЕ, как glibc/macOS `printf`
//! (док `Config::render`) — порту нужен тот же допуск, что C++-реконструкции, не третий.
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

/// Применить строки `type key value` (`i`/`f`/`s`) к `c`, как делит `istringstream` C++-харнесса:
/// первый токен после символа типа — ключ, остаток строки (со снятым одним ведущим пробелом) —
/// значение, строковые значения сохраняют внутренние пробелы. `false` с печатью строки, если
/// `i`/`f` не разобрался (одна плохая строка фикстуры роняет только свой случай).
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
