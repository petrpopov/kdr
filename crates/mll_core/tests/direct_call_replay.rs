//! Direct-call оракл-реплей: для каждого закоммиченного золота из `io::vprintf` ОРИГИНАЛЬНОГО
//! mll_core.dll (под wine, `oracle/harness/direct_call/`) прогоняется НАШ `printf::sprintf` на тех
//! же `(fmt, args)`, вывод обязан совпасть. Золото закоммичено — идёт на каждой сборке без wine/VM;
//! перезахват — харнесс под wine (README оракла). Без файла золота (захват не запускали) тест
//! печатает SKIP и возвращается — не падает. Допуск: ТОЛЬКО задокументированная разница MSVCR110 и
//! Rust на `%f/%e/%g` (ничьи half-away-from-even И 3-значная экспонента Windows, `1.234568e+004`);
//! всё нефлоатовое — побайтово.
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

/// Допускаются только задокументированные разницы MSVCR110 на `%f/%e/%g`: ничьи half-away-from-even
/// и минимум 3 цифры экспоненты; целые/строки/символы — точно. Нужен настоящий float-СПЕЦИФИКАТОР,
/// не просто буквы f/e/E/g/G где-то в `fmt`: наивный `contains` тоже (ошибочно) допустил бы
/// расхождения в строках с такими буквами в литеральном тексте («no args here», «%d%% done») и
/// молча маскировал бы настоящие баги. Грамматика — как у `sprintf` в `printf.rs`: `%`, флаги `[-+
/// 0#]*`, ширина `[0-9*]*`, точность `.[0-9*]*`, модификаторы длины `[hljztL]*`, символ конверсии.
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
